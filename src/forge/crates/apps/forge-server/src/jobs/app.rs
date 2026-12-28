//! `app.action`: deploys or operates one service on one node.
//!
//! Payload: `{"service_id", "server_id", "action", "tail"}` — no secrets. The
//! dispatch step builds the [`AppSpec`], unsealing secret environment values
//! only into the signed command (memory and the mTLS link); the node helper
//! validates the spec again before writing anything.
//!
//! Host bind mounts of a container outside the app's own folder
//! (`/srv/forge/apps/<ns>/<app>/`) and the node's approved file roots need
//! `stack.privileged` (administrators, MFA), like compose stacks: the API
//! lists them in the payload as `privileged_mounts`, which makes the job
//! re-authorize `stack.privileged` at every step, and a deploy refuses any
//! such mount that the payload does not list (an edit after submission).
//! System paths, the Docker socket and Forge's own folders stay refused for
//! everyone ([`AppSpec::validate`]).
//!
//! A container deploy whose image lives in a private registry known to the
//! workspace carries Docker's `X-Registry-Auth` in the command's own
//! `registry_auth` field, resolved in the step like the secrets above. It is
//! never part of the spec (which the node writes to disk), the job payload,
//! its state or the audit log.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_catalog::secret_files::MountedFile;
use forge_catalog::stacks::{normalize_abs, within};
use forge_catalog::{AppSpec, Runtime};
use forge_core::files::FileRepository;
use forge_core::model::{AgentStatus, AuditEvent, AuditOutcome, Service};
use forge_core::ports::{ServerRepository, ServiceRepository};
use forge_core::tags::{ADOPTED_FACT, ADOPTED_UNITS_FACT, LOG_FILES_FACT};
use forge_core::{Action, Clock, EntityKind, EntityRef, ServerId, ServiceId, WorkspaceId};
use forge_jobs::{JobHandler, StepContext, StepError};
use forge_nodes::node_fit::Needs;
use forge_proto::messages::AppAction;
use forge_proto::{Command, CommandSigner};
use forge_secrets::Envelope;
use serde::Deserialize;
use serde_json::{Value, json};

const COMMAND_TTL: Duration = Duration::from_secs(120);

/// AAD binding a sealed value to its service and variable.
#[must_use]
pub fn env_aad(app: ServiceId, key: &str) -> String {
    format!("app:{app}:env:{key}")
}

/// Builds the node spec. With `envelope`, secret values are unsealed; without
/// it (validation), they are replaced by a placeholder.
pub fn build_spec(app: &Service, envelope: Option<&Envelope>) -> Result<AppSpec, String> {
    let mut v = app.spec.clone();
    let mut env = Vec::new();

    for e in &app.env {
        let value = if e.secret {
            match (envelope, &e.sealed) {
                (Some(env), Some(sealed)) => String::from_utf8(
                    env.open(sealed, &env_aad(app.id, &e.key)).map_err(|_| format!("cannot unseal `{}`", e.key))?,
                )
                .map_err(|_| format!("`{}` is not UTF-8", e.key))?,
                (Some(_), None) => return Err(format!("secret `{}` has no value", e.key)),
                (None, _) => "secret".to_owned(),
            }
        } else {
            e.value.clone().unwrap_or_default()
        };

        env.push(json!([e.key, value]));
    }

    // `mesh` (default on) is the service's choice; the job decides the
    // network per node (`AppJob::attach_mesh`), so it never reaches a node.
    // `on_node_failure` is the reconciler's (D-177); it never reaches a
    // node either, nor does the orchestration of a services file (D-178)
    // or the console link (a URL the console opens).
    // The secret and config file references are resolved into values by
    // the deploy step (`AppJob::resolved_spec`), never here (D-179).
    let mut refs = Vec::new();

    if let Some(m) = v.as_object_mut() {
        m.remove("mesh");
        m.remove("on_node_failure");
        m.remove(forge_catalog::compose_native::SPEC_KEY);
        m.remove(forge_catalog::console_link::SPEC_KEY);
        m.remove(crate::service_spec::INJECT_LOG_KEY);
        m.remove(crate::service_spec::COLLECT_LOGS);

        if let Some(r) = m.remove(forge_catalog::secret_files::SPEC_KEY).filter(|r| !r.is_null()) {
            refs = serde_json::from_value::<Vec<forge_catalog::secret_files::FileRef>>(r)
                .map_err(|e| format!("invalid secret files: {e}"))?;
        }
    }

    forge_catalog::secret_files::validate_refs(&refs)?;

    v["name"] = json!(app.name);
    v["runtime"] = json!(app.runtime);
    v["env"] = Value::Array(env);

    // An adopted container runs the service until the first deploy replaces
    // it (D-180); an adopted unit always does (D-186).
    if let Some(c) = app.adopted_from.as_deref().filter(|c| !c.is_empty()) {
        let field =
            if app.runtime == forge_core::model::Runtime::Systemd { "adopted_unit" } else { "adopted_container" };
        v[field] = json!(c);
    }

    let spec: AppSpec = serde_json::from_value(v).map_err(|e| format!("invalid service: {e}"))?;
    spec.validate()?;

    Ok(spec)
}

/// Replaces `${forge.settings.<key>}` in environment values with instance settings.
pub fn expand_settings(spec: &mut AppSpec, settings: &[(String, String)]) -> Result<(), String> {
    const OPEN: &str = "${forge.settings.";

    for (k, v) in &mut spec.env {
        let mut out = String::new();
        let mut rest = v.as_str();

        while let Some(at) = rest.find(OPEN) {
            out.push_str(&rest[..at]);
            let tail = &rest[at + OPEN.len()..];
            let end = tail.find('}').ok_or_else(|| format!("unterminated setting reference in `{k}`"))?;
            let name = &tail[..end];
            let value = settings
                .iter()
                .find(|(s, _)| s == name)
                .map(|(_, v)| v.as_str())
                .ok_or_else(|| format!("`{k}` references unknown setting `{name}`"))?;
            out.push_str(value);
            rest = &tail[end + 1..];
        }

        out.push_str(rest);
        *v = out;
    }

    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct Payload {
    service_id: ServiceId,
    server_id: ServerId,
    action: String,
    #[serde(default)]
    tail: u32,
    /// `follow`: where the previous segment stopped.
    #[serde(default)]
    cursor: String,
    /// Container volumes outside the app folder and the approved roots that
    /// the submitter was authorized for (`stack.privileged`).
    #[serde(default)]
    privileged_mounts: Vec<String>,
    /// `deploy` by a tag watch: run `image@digest` (absent from older jobs).
    #[serde(default)]
    pinned_digest: Option<String>,
}

/// The container volumes of `spec` whose host path lies outside the app's own
/// folder and the approved file `roots`: they need `stack.privileged`. Empty
/// for native apps (no volumes).
#[must_use]
pub fn privileged_mounts(spec: &AppSpec, roots: &[String]) -> Vec<String> {
    if spec.runtime != Runtime::Container {
        return Vec::new();
    }

    let own = spec.home();
    let allowed: Vec<String> =
        std::iter::once(own).chain(roots.iter().cloned()).filter_map(|r| normalize_abs(&r)).collect();

    let mounts = spec.volumes.iter().filter(|v| {
        // A named volume is Docker's storage, never a host folder.
        let Some(host) = forge_catalog::apps::volume_host_path(v) else { return false };

        // A system path (a read-only `/etc` folder, the only kind a service
        // may mount) stays privileged even inside an approved root.
        normalize_abs(host)
            .is_none_or(|h| forge_catalog::stacks::is_system_path(&h) || !allowed.iter().any(|r| within(&h, r)))
    });

    // Added capabilities, devices and sysctls need the same approval, as
    // on the stack path (`stacks::check`).
    mounts.cloned().chain(spec.options().privileged()).collect()
}

#[derive(Debug)]
pub struct AppJob {
    pub hub: Arc<dyn forge_core::node_commands::NodeCommands>,
    pub signer: Arc<CommandSigner>,
    pub servers: Arc<dyn ServerRepository>,
    pub apps: Arc<dyn ServiceRepository>,
    pub settings: Arc<dyn forge_core::ports::SettingsRepository>,
    pub installations: Arc<dyn forge_core::ports::InstallationRepository>,
    /// Approved file roots per node (bind mounts may use them).
    pub files: Arc<dyn FileRepository>,
    /// Credential vault items mounted as secret and config files (D-179).
    pub vault: Arc<dyn forge_core::ports::VaultRepository>,
    /// Records the account a native app runs as after a deploy (D-081).
    pub audit: Arc<dyn forge_core::ports::AuditRecorder>,
    pub envelope: Envelope,
    pub clock: Arc<dyn Clock>,
    /// Which copy (slot) of a service serves on each node (#73).
    pub deploys: Arc<dyn forge_core::deploy::DeploymentRepository>,
    pub releases: Arc<dyn forge_core::deploy::ReleaseRepository>,
    /// Cluster networks and node facts: whether a container joins the
    /// node's cluster container network (D-172).
    pub fabrics: Arc<dyn forge_core::ports::FabricRepository>,
    pub facts: Arc<dyn forge_core::tags::FactsRepository>,
    /// Credentials for private images, resolved per step (never stored).
    pub registries: Arc<crate::registries::RegistryService>,
    /// Managed log keys of services that inject theirs (D-187).
    pub logs: Arc<forge_telemetry::logs::Logs>,
    /// Asks a node whether it has what a service names (D-331).
    pub fit: forge_nodes::node_fit::NodeFit,
    /// Re-applies endpoints when a copy goes; set once the API exists.
    pub effects: Arc<std::sync::OnceLock<Arc<dyn crate::deploy::RolloutEffects>>>,
}

/// Whether `action` on a node pulls the image of `spec`: only a container
/// deploy does (start, stop, probe and the rest act on what is there).
#[must_use]
pub fn pulls_image(spec: &AppSpec, action: &str) -> bool {
    spec.runtime == Runtime::Container && action == "deploy" && !spec.image.is_empty()
}

/// Whether a node with `facts` can take a spec with step-1 container
/// options. No facts yet (a node that just enrolled or updated) is
/// retryable: the job's attempt limit (2 for `app.action`, 3 on the deploy
/// path) turns it into a failure with this message if the node never
/// reports. Facts without the `container_options` flag mean an older agent.
pub fn agent_takes_options(facts: Option<&Value>) -> Result<(), StepError> {
    let Some(facts) = facts else {
        return Err(retry(
            "the node has not reported its facts yet, so Forge cannot tell whether its agent supports this service's container options; deploy again once the node is online",
        ));
    };

    if facts.get("container_options").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }

    Err(StepError::Fatal(
        "this node's agent is too old for the restart policy, capabilities, ulimits, tmpfs, DNS, sysctls, devices, init or networks this service uses; update the agent first".into(),
    ))
}

/// Whether a node with `facts` can take a spec with secret and config
/// files (D-179): only agents that report `service_files: true` write them;
/// older ones refuse the field, so the step fails here with a clear
/// message instead. No facts yet is retryable, as for container options.
pub fn agent_takes_files(facts: Option<&Value>) -> Result<(), StepError> {
    let Some(facts) = facts else {
        return Err(retry(
            "the node has not reported its facts yet, so Forge cannot tell whether its agent supports secret and config files; deploy again once the node is online",
        ));
    };

    if facts.get("service_files").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }

    Err(StepError::Fatal(
        "this node's agent is too old for the secret and config files this service mounts; update the agent first"
            .into(),
    ))
}

/// Whether the node's agent acts on an adopted container (D-180): only
/// agents that report `adopted_containers: true`; older ones refuse the field.
pub fn agent_takes_adopted(facts: Option<&Value>) -> Result<(), StepError> {
    let Some(facts) = facts else {
        return Err(retry(
            "the node has not reported its facts yet, so Forge cannot tell whether its agent supports adopted containers; try again once the node is online",
        ));
    };

    if facts.get(ADOPTED_FACT).and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }

    Err(StepError::Fatal("this node's agent is too old for adopted containers; update the agent first".into()))
}

/// The variable that carries a service's managed log key (D-187).
pub const LOG_KEY_ENV: &str = "FORGE_LOG_KEY";

/// The systemd unit a service was adopted from (D-186): Forge never
/// deploys it. `None` for every other service.
#[must_use]
pub fn adopted_unit(app: &Service) -> Option<&str> {
    app.adopted_from.as_deref().filter(|u| app.runtime == forge_core::model::Runtime::Systemd && !u.is_empty())
}

/// The refusal when a deploy targets an adopted unit.
pub const ADOPTED_UNIT_NO_DEPLOY: &str =
    "this service adopts an existing systemd unit, which Forge does not deploy; start, stop or restart it instead";

/// Whether a service wants the cluster container network: containers only,
/// unless its spec sets `"mesh": false`.
#[must_use]
pub fn mesh_wanted(app: &Service) -> bool {
    app.runtime == forge_core::model::Runtime::Container && app.spec.get("mesh") != Some(&Value::Bool(false))
}

/// Instance status while an action runs.
#[must_use]
pub fn busy_status(action: &str) -> Option<forge_core::model::InstanceStatus> {
    match action {
        "deploy" => Some(forge_core::model::InstanceStatus::Deploying),
        "remove" => Some(forge_core::model::InstanceStatus::Removing),
        "start" => Some(forge_core::model::InstanceStatus::Starting),
        "stop" => Some(forge_core::model::InstanceStatus::Stopping),
        "restart" => Some(forge_core::model::InstanceStatus::Restarting),
        _ => None,
    }
}

fn payload(ctx: &StepContext) -> Result<Payload, StepError> {
    serde_json::from_value(ctx.job.payload.clone()).map_err(|e| StepError::Fatal(format!("bad payload: {e}")))
}

fn retry(e: impl std::fmt::Display) -> StepError {
    StepError::Retryable(e.to_string())
}

impl AppJob {
    /// Audits the account a native app now runs as on the node (D-081): the
    /// node resolves it (`<ns>-<app>`, hashed on a clash), so the API's
    /// `service.deploy` record cannot carry it.
    async fn audit_account(&self, ctx: &StepContext, p: &Payload, user: &str) {
        let Ok(Some(app)) = self.apps.get_service(p.service_id).await else { return };
        let action = if p.action == "prepare" { "service.instance.prepared" } else { "service.instance.deployed" };
        let ev = AuditEvent::new(
            &ctx.job.principal,
            action,
            EntityRef::new(EntityKind::Server, p.server_id),
            AuditOutcome::Success,
        )
        .in_org(Some(app.workspace_id))
        .with_details(json!({ "service": app.name, "service_id": p.service_id, "user": user }));

        if let Err(e) = self.audit.record(ev).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }

    /// Creates (`present`) or removes the app's automatic file root on the
    /// node (F-05). Idempotent, so a repeated step is harmless.
    async fn sync_app_root(&self, ctx: &StepContext, p: &Payload, present: bool) -> Result<(), StepError> {
        let Some(app) = self.apps.get_service(p.service_id).await.map_err(retry)? else { return Ok(()) };
        let actor = ctx.job.principal.to_string();

        if present {
            let server = self.servers.get_server(p.server_id).await.map_err(retry)?;
            crate::app_roots::ensure(self.files.as_ref(), self.audit.as_ref(), &actor, self.clock.now(), &app, &server)
                .await
                .map_err(retry)?;
        } else {
            crate::app_roots::remove(self.files.as_ref(), self.audit.as_ref(), &actor, &app, p.server_id)
                .await
                .map_err(retry)?;
        }

        Ok(())
    }

    async fn update(
        &self,
        p: &Payload,
        ctx: &StepContext,
        f: impl FnOnce(&mut forge_core::model::ServiceInstance),
    ) -> Result<(), StepError> {
        let instances = self.apps.list_instances(p.service_id).await.map_err(retry)?;
        let Some(mut i) = instances.into_iter().find(|i| i.server_id == p.server_id) else { return Ok(()) };
        f(&mut i);
        i.last_job_id = Some(ctx.job.id);
        i.updated_at = self.clock.now();

        self.apps.put_instance(&i).await.map_err(retry)
    }

    /// Waits (up to 45 minutes) until every runtime the app needs is
    /// installed on the node; fails when one of their installs failed.
    ///
    /// A container also waits for a Docker Engine install that is running on
    /// the node (the deploy request starts one when the node has none). An
    /// engine Forge has no record of is not waited for: it was installed
    /// outside Forge, or the node reports that it is missing.
    async fn wait_for_runtimes(&self, spec: &AppSpec, server: ServerId) -> Result<(), StepError> {
        let container = spec.runtime == Runtime::Container;
        if spec.dependencies.is_empty() && !container {
            return Ok(());
        }

        let deadline = tokio::time::Instant::now() + Duration::from_secs(45 * 60);
        let mut waited_for_engine = false;

        loop {
            let have = self.installations.list_installations(Some(server)).await.map_err(retry)?;
            let mut waiting = Vec::new();

            if container {
                match engine_wait(&have, waited_for_engine) {
                    EngineWait::Ready => {}
                    EngineWait::Installing => {
                        waited_for_engine = true;
                        waiting.push("Docker Engine".to_owned());
                    }
                    EngineWait::Failed(why) => return Err(StepError::Fatal(why)),
                }
            }

            for d in &spec.dependencies {
                let name = forge_catalog::find(&d.package).map_or(d.package.as_str(), |p| p.name);

                match have.iter().find(|x| x.package == d.package && x.version == d.version) {
                    Some(x) if x.status == forge_core::model::InstallationStatus::Installed => {}
                    Some(x) if x.status == forge_core::model::InstallationStatus::Failed => {
                        return Err(StepError::Fatal(format!("{name} {} failed to install on this node", d.version)));
                    }
                    Some(_) => waiting.push(format!("{name} {}", d.version)),
                    None => {
                        return Err(StepError::Fatal(format!(
                            "{name} {} is not installed on this node; deploy again to install it",
                            d.version
                        )));
                    }
                }
            }

            if waiting.is_empty() {
                return Ok(());
            }

            if tokio::time::Instant::now() >= deadline {
                return Err(StepError::Fatal(format!("timed out waiting for {}", waiting.join(", "))));
            }

            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }

    /// The spec `app` runs with on a node, before any slot is applied:
    /// secrets unsealed, setting references expanded and secret files read.
    pub async fn resolved_spec(&self, app: &Service, actor: &str) -> Result<AppSpec, StepError> {
        let mut spec = build_spec(app, Some(&self.envelope)).map_err(StepError::Fatal)?;
        let settings = self.settings.all_settings().await.map_err(retry)?;
        expand_settings(&mut spec, &settings).map_err(StepError::Fatal)?;

        spec.files = self.secret_files(app).await?;
        self.inject_log_key(app, actor, &mut spec).await?;
        spec.validate().map_err(StepError::Fatal)?;

        Ok(spec)
    }

    /// For a service that asks for it (D-187): its managed ingest key as
    /// `FORGE_LOG_KEY` and in `OTEL_EXPORTER_OTLP_HEADERS`. A value the
    /// service sets itself wins. The token goes only into the signed command.
    async fn inject_log_key(&self, app: &Service, actor: &str, spec: &mut AppSpec) -> Result<(), StepError> {
        if !crate::service_spec::injects_log_key(app) {
            return Ok(());
        }

        let (token, made) = self.logs.managed_token(app.id).await.map_err(retry)?;

        // Making a credential is a mutation: audited as whoever deployed.
        if let Some(key) = made {
            let ev = AuditEvent::new(
                actor,
                forge_telemetry::logs::AUDIT_KEY_CREATE,
                EntityRef::new(EntityKind::Service, app.id),
                AuditOutcome::Success,
            )
            .in_org(Some(app.workspace_id))
            .with_details(json!({ "service": app.name, "key_id": key.id, "name": key.name, "prefix": key.prefix, "managed": true }));

            if let Err(e) = self.audit.record(ev).await {
                tracing::error!(error = %e, "audit write failed");
            }
        }

        let vars =
            // The OTel spec URL-decodes header values: the space is `%20`.
            [(LOG_KEY_ENV, token.clone()), ("OTEL_EXPORTER_OTLP_HEADERS", format!("Authorization=Bearer%20{token}"))];

        for (k, v) in vars {
            if !spec.env.iter().any(|(have, _)| have == k) {
                spec.env.push((k.to_owned(), v));
            }
        }

        Ok(())
    }

    /// The service's secret and config files with their values, unsealed
    /// from the credential vault here, in the step (D-179). The values go
    /// only into the signed command; errors name the item, never a value.
    async fn secret_files(&self, app: &Service) -> Result<Vec<MountedFile>, StepError> {
        let refs = crate::service_spec::stored_refs(Some(&app.spec));

        if refs.is_empty() {
            return Ok(Vec::new());
        }

        let items = self.vault.list_vault_items(app.workspace_id).await.map_err(retry)?;
        let mut files = Vec::with_capacity(refs.len());

        for r in &refs {
            let item = items.iter().find(|i| i.name == r.item).ok_or_else(|| {
                StepError::Fatal(format!(
                    "the credential vault item `{}` (mounted at {}) does not exist; create it or change the service",
                    r.item, r.target
                ))
            })?;
            let plain = self
                .envelope
                .open(&item.sealed, &forge_core::model::vault_aad(item.id))
                .map_err(|_| StepError::Fatal(format!("cannot unseal the credential vault item `{}`", r.item)))?;
            let value = String::from_utf8(plain)
                .map_err(|_| StepError::Fatal(format!("the credential vault item `{}` is not text", r.item)))?;
            files.push(MountedFile::new(r, value));
        }

        Ok(files)
    }

    /// Connects a container to `server`'s cluster container network when the
    /// service wants it, the network is up there and the agent can take the
    /// field; otherwise leaves `spec` as it is.
    pub async fn attach_mesh(&self, app: &Service, spec: &mut AppSpec, server: ServerId) -> Result<(), StepError> {
        if !mesh_wanted(app) {
            return Ok(());
        }

        let node = self.servers.get_server(server).await.map_err(retry)?;
        let fabric = forge_nodes::mesh::fabric_nodes(self.fabrics.as_ref(), node.workspace_id).await;
        let capable = forge_nodes::mesh::mesh_capable(self.facts.as_ref(), server).await;
        let (net, _) = forge_nodes::mesh::decide_mesh(
            fabric.get(&server.to_string()),
            forge_nodes::mesh::MeshFlags { capable, stack_off: false },
            &node.hostname,
        );
        spec.mesh_network = net;

        Ok(())
    }

    /// Refuses a spec with step-1 container options for an agent that does
    /// not report the `container_options` fact: older agents refuse unknown
    /// fields, so the command would fail there with a less useful message.
    pub async fn ensure_agent_takes(&self, spec: &AppSpec, server: ServerId) -> Result<(), StepError> {
        let options = spec.options().needs_new_agent();
        let adopted = !spec.adopted_container.is_empty();
        let unit = !spec.adopted_unit.is_empty();
        let log_files = !spec.log_files.is_empty();

        if !options && !adopted && !unit && !log_files && spec.files.is_empty() {
            return Ok(());
        }

        let facts = self.facts.facts_of(server).await.map_err(retry)?;
        let facts = facts.as_ref().map(|(f, _)| f);

        if adopted {
            agent_takes_adopted(facts)?;
        }

        if log_files && facts.and_then(|f| f.get(LOG_FILES_FACT)).and_then(Value::as_bool) != Some(true) {
            return Err(StepError::Fatal(
                "this node's agent is too old to tail log files; update the agent first".into(),
            ));
        }

        if unit && facts.and_then(|f| f.get(ADOPTED_UNITS_FACT)).and_then(Value::as_bool) != Some(true) {
            return Err(StepError::Fatal(
                "this node's agent is too old for adopted units; update the agent first".into(),
            ));
        }

        if options {
            agent_takes_options(facts)?;
        }

        if spec.files.is_empty() {
            return Ok(());
        }

        agent_takes_files(facts)
    }

    /// Puts `spec` into the copy that serves on `server` (#73): a service
    /// rolled out side by side runs in slot `a` or `b` with its own ports;
    /// one deployed only in place keeps its single instance.
    pub async fn serving_slot(&self, spec: &mut AppSpec, app: ServiceId, server: ServerId) -> Result<(), StepError> {
        let slots = self.deploys.list_slots(app).await.map_err(retry)?;
        let serving = slots
            .iter()
            .filter(|s| s.server_id == server)
            .max_by_key(|s| (s.weight, s.state == forge_core::model::SlotState::Ready, s.release_number))
            .map(|s| s.slot.clone());
        let Some(slot) = serving.as_deref().and_then(forge_catalog::deploy::Slot::parse) else { return Ok(()) };

        self.into_slot(spec, app, slot).await.map(|_| ())
    }

    /// Rewrites `spec` for `slot` with the slot's host ports (allocated on
    /// first use). Returns service port → slot port.
    pub async fn into_slot(
        &self,
        spec: &mut AppSpec,
        app: ServiceId,
        slot: forge_catalog::deploy::Slot,
    ) -> Result<std::collections::BTreeMap<u16, u16>, StepError> {
        let count = match spec.runtime {
            Runtime::Container => spec.ports.len(),
            _ => usize::from(spec.listen_port.is_some()),
        };

        let range = forge_catalog::deploy::SLOT_PORTS;
        let ports = self
            .deploys
            .slot_ports(app, slot.as_str(), u32::try_from(count).unwrap_or(u32::MAX), (*range.start(), *range.end()))
            .await
            .map_err(retry)?;

        forge_catalog::deploy::into_slot(spec, slot, &ports).map_err(StepError::Fatal)
    }

    /// Docker's `X-Registry-Auth` for `action` on `spec`: the registry of
    /// the image's host in `workspace`, when the action pulls (see
    /// [`pulls_image`]). Resolved here, in the step, and sent only in the
    /// signed command; empty for public images and actions that pull nothing.
    pub async fn registry_auth(
        &self,
        workspace: WorkspaceId,
        spec: &AppSpec,
        action: &str,
    ) -> Result<String, StepError> {
        if !pulls_image(spec, action) {
            return Ok(String::new());
        }

        let auth = self.registries.auth_for(workspace, &spec.image).await.map_err(retry)?;

        Ok(auth.map(|a| a.0).unwrap_or_default())
    }

    /// Signs `action` for `spec` (a service of `workspace`), sends it to
    /// `server` and waits up to `wait` for the node's answer. `Ok` carries
    /// the node's output.
    pub async fn send(
        &self,
        principal: &str,
        workspace: WorkspaceId,
        server: ServerId,
        action: &str,
        spec: &AppSpec,
        wait: Duration,
    ) -> Result<Value, StepError> {
        let node = self.servers.get_server(server).await.map_err(|e| StepError::Fatal(e.to_string()))?;
        if node.status == AgentStatus::Revoked {
            return Err(StepError::Fatal("server is revoked".into()));
        }

        // Only a deploy writes the files; other actions never carry values.
        let mut spec = spec.clone();

        if action != "deploy" {
            spec.files.clear();
        }

        self.ensure_agent_takes(&spec, server).await?;
        let registry_auth = self.registry_auth(workspace, &spec, action).await?;
        let spec_json = serde_json::to_string(&spec).map_err(|e| StepError::Fatal(e.to_string()))?;
        let command = Command::AppAction(AppAction {
            action: action.to_owned(),
            spec_json,
            tail: 0,
            cursor: String::new(),
            registry_auth,
        });
        let (body, signed) = self.signer.issue(&server.to_string(), principal, command, self.clock.now(), COMMAND_TTL);
        self.hub.enqueue(server, &body.operation_id, signed.into()).map_err(|e| StepError::Retryable(e.to_string()))?;
        let result = self
            .hub
            .wait(&body.operation_id, wait)
            .await
            .ok_or_else(|| retry(format!("{} did not answer in time", node.hostname)))?;

        if !result.ok {
            return Err(StepError::Fatal(result.error));
        }

        Ok(serde_json::from_str(&result.output).unwrap_or(Value::Null))
    }

    /// Creates the service's automatic file root on `server` (F-05), as a
    /// deploy does. Idempotent.
    pub async fn ensure_app_root(&self, actor: &str, app: &Service, server: ServerId) -> Result<(), StepError> {
        let node = self.servers.get_server(server).await.map_err(retry)?;
        crate::app_roots::ensure(self.files.as_ref(), self.audit.as_ref(), actor, self.clock.now(), app, &node)
            .await
            .map_err(retry)?;

        Ok(())
    }

    /// Waits for the runtimes `spec` needs on `server` (Docker Engine, App
    /// Store runtimes).
    pub async fn runtimes_ready(&self, spec: &AppSpec, server: ServerId) -> Result<(), StepError> {
        self.wait_for_runtimes(spec, server).await
    }

    async fn dispatch(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let p = payload(ctx)?;
        let app = self
            .apps
            .get_service(p.service_id)
            .await
            .map_err(retry)?
            .ok_or_else(|| StepError::Fatal("service not found".into()))?;
        let server = self.servers.get_server(p.server_id).await.map_err(|e| StepError::Fatal(e.to_string()))?;
        if server.status == AgentStatus::Revoked {
            return Err(StepError::Fatal("server is revoked".into()));
        }

        // Also for a tag watch or the reconciler, which do not ask first.
        if p.action == "deploy" {
            crate::deploy::copies::refuse_during_rollout(self.deploys.as_ref(), app.id)
                .await
                .map_err(|e| StepError::Fatal(e.to_string()))?;
        }

        let mut spec = self.resolved_spec(&app, &ctx.job.principal.to_string()).await?;

        if p.action == "deploy"
            && let Some(r) = self.unchanged_release(&app, p.server_id).await.map_err(retry)?
        {
            spec.release = r.number.to_string();
        }

        // A tag watch's deploy runs the digest it read, on every node.
        if let (true, Some(d)) = (p.action == "deploy", p.pinned_digest.as_deref()) {
            spec.image = forge_core::registries::pin_image(&spec.image, d);
        }

        if p.action == "deploy" {
            self.wait_for_runtimes(&spec, p.server_id).await?;
        } else {
            // Only a deploy writes the files; other actions never carry values.
            spec.files.clear();
        }

        self.serving_slot(&mut spec, app.id, p.server_id).await?;
        self.attach_mesh(&app, &mut spec, p.server_id).await?;

        if p.action == "deploy" {
            self.require_fit(&Needs::of(&spec), p.server_id, &ctx.job.principal.to_string()).await?;
        }

        self.bind_mesh_ports(&mut spec, p.server_id).await?;
        self.ensure_agent_takes(&spec, p.server_id).await?;

        if p.action == "deploy" {
            let roots = forge_core::stacks::bind_roots(self.files.as_ref(), p.server_id).await;
            if let Some(v) = privileged_mounts(&spec, &roots).into_iter().find(|v| !p.privileged_mounts.contains(v)) {
                return Err(StepError::Fatal(format!(
                    "`{v}` (a volume outside the app folder and the approved file roots, a capability, a device or a sysctl) needs stack.privileged                      (an administrator with MFA): deploy again as one"
                )));
            }
        }

        let registry_auth = self.registry_auth(app.workspace_id, &spec, &p.action).await?;
        let spec_json = serde_json::to_string(&spec).map_err(|e| StepError::Fatal(e.to_string()))?;
        let command = Command::AppAction(AppAction {
            action: p.action.clone(),
            spec_json,
            tail: p.tail,
            cursor: p.cursor.clone(),
            registry_auth,
        });
        let (body, signed) = self.signer.issue(
            &p.server_id.to_string(),
            &ctx.job.principal.to_string(),
            command,
            self.clock.now(),
            COMMAND_TTL,
        );
        self.hub
            .enqueue(p.server_id, &body.operation_id, signed.into())
            .map_err(|e| StepError::Retryable(e.to_string()))?;
        ctx.set_state("operation_id", json!(body.operation_id));
        ctx.set_state("release", json!(spec.release));
        let busy = busy_status(&p.action);
        let desired = desired_after(&p.action);

        self.update(&p, ctx, |i| {
            if let Some(b) = busy.clone() {
                i.status = b;
            }

            if let Some(d) = desired {
                i.desired = d;
            }

            i.last_error = None;
        })
        .await
    }

    /// The state the node reported in `out`, in the service runtime's own
    /// words (Docker's for a container, systemd's for a native service).
    async fn reported_state(&self, service: ServiceId, out: &Value) -> Result<Option<String>, StepError> {
        let Some(reported) = out.get("state").and_then(Value::as_str) else { return Ok(None) };
        let app = self.apps.get_service(service).await.map_err(retry)?;

        let state = match app.as_ref().and_then(|a| a.runtime.known()) {
            Some(runtime) => runtime.instance_state(reported),
            None => reported.to_owned(),
        };

        Ok(Some(state))
    }

    async fn await_result(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let p = payload(ctx)?;

        let op = match ctx.state_value("operation_id").and_then(Value::as_str).map(str::to_owned) {
            Some(op) if self.hub.is_tracked(&op) => op,
            _ => {
                self.dispatch(ctx).await?;
                ctx.state_value("operation_id").and_then(Value::as_str).unwrap_or_default().to_owned()
            }
        };

        let wait =
            if matches!(p.action.as_str(), "deploy") { Duration::from_secs(35 * 60) } else { Duration::from_secs(90) };
        let app = self.apps.get_service(p.service_id).await.map_err(retry)?;

        let wait = match &app {
            Some(app) => self.wait_with_stop(app, p.server_id, &p.action, wait).await?,
            None => wait,
        };

        let result = self.hub.wait(&op, wait).await.ok_or_else(|| retry("the node did not report a result in time"))?;
        if !result.ok {
            let message = result.error.clone();
            let deploy = p.action == "deploy";
            self.update(&p, ctx, |i| {
                if deploy {
                    i.status = forge_core::model::InstanceStatus::Failed;
                } else if i.status.as_str().ends_with("ing") || i.status.as_str() == "running-job" {
                    i.status = forge_core::model::InstanceStatus::Deployed;
                }

                i.last_error = Some(message.clone());
            })
            .await?;

            return Err(StepError::Fatal(message));
        }

        let out: Value = serde_json::from_str(&result.output).unwrap_or(Value::Null);
        ctx.set_state("output", out.clone());

        if p.action == "remove" {
            self.sync_app_root(ctx, &p, false).await?;
            let served = self.served_there(p.service_id, p.server_id).await?;
            self.apps.delete_instance(p.service_id, p.server_id).await.map_err(retry)?;

            if served {
                self.leave_endpoints(ctx, p.service_id).await;
            }

            return Ok(());
        }

        if matches!(p.action.as_str(), "deploy" | "prepare") {
            if let Some(user) = out.get("user").and_then(Value::as_str) {
                self.audit_account(ctx, &p, user).await;
            }

            self.sync_app_root(ctx, &p, true).await?;
        }

        // The node now has the vault values as they were when the job
        // started; a rotation after that keeps the service marked (D-179).
        if p.action == "deploy" {
            self.apps.clear_secrets_changed(p.service_id, ctx.job.created_at).await.map_err(retry)?;

            // The node replaced the adopted container (D-180).
            self.apps.clear_adopted(p.service_id).await.map_err(retry)?;

            let digest = out.get("image_digest").and_then(Value::as_str);
            self.record_in_place(p.service_id, p.server_id, digest).await?;

            // A watched tag compares the registry with what runs now (issue
            // #94). Best effort: the watch falls back to the last answer.
            if let Some(d) = out.get("image_digest").and_then(Value::as_str).filter(|d| d.starts_with("sha256:"))
                && let Err(e) =
                    crate::tag_watch::deployed(self.settings.as_ref(), p.service_id, d, self.clock.now()).await
            {
                tracing::warn!(service = %p.service_id, error = %e, "recording the deployed digest failed");
            }
        }

        let state = self.reported_state(p.service_id, &out).await?;
        let release = ctx.state_value("release").and_then(Value::as_str).map(str::to_owned);

        self.update(&p, ctx, |i| {
            settle(i, &p.action, state);

            if p.action == "deploy" {
                i.deployed_release = release;
            }
        })
        .await
    }
}

/// What an instance should be doing after `action` (D-177); `None` for
/// actions that leave it as it was (status, logs, prepare, remove).
#[must_use]
pub fn desired_after(action: &str) -> Option<forge_core::model::InstanceDesired> {
    use forge_core::model::InstanceDesired;

    match action {
        "deploy" | "start" | "restart" => Some(InstanceDesired::Running),
        "stop" => Some(InstanceDesired::Stopped),
        _ => None,
    }
}

/// Records a successful action on the instance. `reported` is the state the
/// node answered with. Not every answer has one (a container's `follow`
/// segment only carries log lines): the last known state then stays, so
/// reading logs never makes a running instance look stopped (issue #64).
/// Reading status or logs keeps a `drifted` or `stranded` mark: only a
/// change made on the node clears it (D-177).
fn settle(i: &mut forge_core::model::ServiceInstance, action: &str, reported: Option<String>) {
    let read = matches!(action, "status" | "logs" | "follow");
    let marked =
        matches!(i.status, forge_core::model::InstanceStatus::Drifted | forge_core::model::InstanceStatus::Stranded);

    if (i.status != forge_core::model::InstanceStatus::Pending || action == "deploy") && !(read && marked) {
        i.status = forge_core::model::InstanceStatus::Deployed;
    }

    if reported.is_some() {
        i.state = reported;
    }
}

/// What a container deploy does about Forge's Docker Engine installation on the node.
#[derive(Debug, PartialEq, Eq)]
enum EngineWait {
    /// Go on: installed, or nothing to wait for.
    Ready,
    /// An install (or another package action) is running.
    Installing,
    /// The install this deploy waited for failed.
    Failed(String),
}

/// `waited`: this deploy already saw the install running. Only then is a
/// failed record this deploy's problem; an older failure (a failed update of
/// a working engine) says nothing about whether Docker answers now.
fn engine_wait(installations: &[forge_core::model::Installation], waited: bool) -> EngineWait {
    use crate::container_runtime::Recorded;

    match crate::container_runtime::recorded(installations) {
        Recorded::Busy => EngineWait::Installing,
        Recorded::Failed if waited => {
            let why = crate::container_runtime::installation(installations)
                .and_then(|i| i.last_error.as_deref())
                .unwrap_or("see its install job");
            EngineWait::Failed(format!(
                "Docker Engine failed to install on this node ({why}); fix it or install Docker Engine there, then deploy again"
            ))
        }
        Recorded::Installed | Recorded::None | Recorded::Failed => EngineWait::Ready,
    }
}

#[async_trait]
impl JobHandler for AppJob {
    fn kind(&self) -> &'static str {
        crate::service_jobs::APP_ACTION_KIND
    }

    fn steps(&self) -> &'static [&'static str] {
        &["dispatch", "await_result"]
    }

    fn required_action(&self, payload: &Value) -> Action {
        if payload.get("privileged_mounts").and_then(Value::as_array).is_some_and(|m| !m.is_empty()) {
            return Action::StackPrivileged;
        }

        match payload.get("action").and_then(Value::as_str) {
            Some("status" | "logs" | "follow") => Action::View,
            _ => Action::Deploy,
        }
    }

    async fn run_step(&self, index: usize, ctx: &mut StepContext) -> Result<(), StepError> {
        match index {
            0 => self.dispatch(ctx).await,
            _ => self.await_result(ctx).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Found on the lab: `forge services adopt` read the stored facts and
    /// called every current agent too old, because this fact was dropped.
    #[test]
    fn the_adopted_containers_fact_is_kept() {
        let v = serde_json::json!({ forge_core::tags::ADOPTED_FACT: true });
        let k = forge_nodes::facts::keep(&v);

        assert!(agent_takes_adopted(Some(&k)).is_ok());
    }

    #[test]
    fn missing_facts_are_retried_and_old_agents_refused() {
        assert!(matches!(agent_takes_options(None), Err(StepError::Retryable(_))), "no facts yet");
        assert!(matches!(agent_takes_options(Some(&json!({ "agent_version": "1.0" }))), Err(StepError::Fatal(_))));
        assert!(matches!(agent_takes_options(Some(&json!({ "container_options": false }))), Err(StepError::Fatal(_))));
        assert!(agent_takes_options(Some(&json!({ "container_options": true }))).is_ok());
    }

    #[test]
    fn expands_setting_references() {
        let mut spec: AppSpec = serde_json::from_value(json!({
            "environment": "uat", "name": "api", "runtime": "systemd", "command": "x",
            "env": [["URL", "https://${forge.settings.company.domain}/api"], ["PLAIN", "v"]]
        }))
        .unwrap();
        let settings = vec![("company.domain".to_owned(), "acme.test".to_owned())];
        expand_settings(&mut spec, &settings).unwrap();
        assert_eq!(spec.env[0].1, "https://acme.test/api");
        spec.env[1].1 = "${forge.settings.missing}".into();
        assert!(expand_settings(&mut spec, &settings).is_err());
    }

    fn instance(status: &str, state: Option<&str>) -> forge_core::model::ServiceInstance {
        forge_core::model::ServiceInstance {
            service_id: ServiceId::new(),
            server_id: ServerId::new(),
            role: forge_core::model::InstanceRole::Active,
            status: forge_core::model::InstanceStatus::from_name(status),
            state: state.map(str::to_owned),
            last_job_id: None,
            last_error: None,
            updated_at: forge_core::Timestamp(0),
            desired: forge_core::model::InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        }
    }

    /// Issue #64: `forge services list` showed 0/2 running after two good
    /// deploys. A container's `follow` segment (the console's live log view,
    /// `forge services logs --follow`) answers without a state, and that used to
    /// overwrite the state the deploy had recorded.
    #[test]
    fn an_answer_without_a_state_keeps_the_last_known_one() {
        let mut i = instance("deploying", None);
        settle(&mut i, "deploy", Some("active".into()));
        assert_eq!((i.status.as_str(), i.state.as_deref()), ("deployed", Some("active")));
        settle(&mut i, "follow", None);
        assert_eq!(i.state.as_deref(), Some("active"), "following logs changes nothing");

        // A reported state still replaces it.
        settle(&mut i, "stop", Some("exited".into()));
        assert_eq!(i.state.as_deref(), Some("exited"));

        // A placement that was never deployed stays pending for read-only actions.
        let mut p = instance("pending", None);
        settle(&mut p, "status", Some("not-deployed".into()));
        assert_eq!(p.status, forge_core::model::InstanceStatus::Pending);
    }

    #[test]
    fn a_container_deploy_waits_for_a_docker_install_that_is_running() {
        let docker = |status: &str, error: Option<&str>| forge_core::model::Installation {
            id: forge_core::InstallationId::new(),
            workspace_id: forge_core::WorkspaceId::new(),
            server_id: ServerId::new(),
            package: forge_catalog::apps::DOCKER_PACKAGE.into(),
            version: "stable".into(),
            params: std::collections::BTreeMap::new(),
            status: forge_core::model::InstallationStatus::from_name(status),
            state: None,
            env: std::collections::BTreeMap::new(),
            last_job_id: None,
            last_error: error.map(str::to_owned),
            versions: None,
            update_policy: forge_core::model::UpdatePolicy::Notify,
            created_at: forge_core::Timestamp(0),
            updated_at: forge_core::Timestamp(0),
        };
        assert_eq!(engine_wait(&[], false), EngineWait::Ready, "installed outside Forge, or the node will say");
        assert_eq!(engine_wait(&[docker("installed", None)], false), EngineWait::Ready);
        assert_eq!(engine_wait(&[docker("installing", None)], false), EngineWait::Installing);

        // The install this deploy waited for failed: say so, with the reason.
        let failed = [docker("failed", Some("apt: no route to download.docker.com"))];
        match engine_wait(&failed, true) {
            EngineWait::Failed(why) => {
                assert!(why.starts_with("Docker Engine failed to install on this node"), "{why}");
                assert!(why.contains("no route to download.docker.com"), "{why}");
            }
            other => panic!("{other:?}"),
        }

        // An old failure (say a failed update of a working engine) does not stop a deploy.
        assert_eq!(engine_wait(&failed, false), EngineWait::Ready);
    }

    fn container(volumes: &[&str]) -> AppSpec {
        serde_json::from_value(json!({
            "environment": "uat", "name": "api", "runtime": "container", "image": "nginx:1",
            "volumes": volumes,
        }))
        .unwrap()
    }

    /// Host paths the deny-list misses but that lead to root on the node or
    /// to another tenant's data need `stack.privileged` (security regression).
    #[test]
    fn mounts_outside_the_app_folder_and_approved_roots_are_privileged() {
        let roots = vec!["/srv/data".to_owned()];

        for v in [
            "/var/spool/cron:/c",                    // a root crontab
            "/var/lib/dpkg:/d",                      // package scripts run as root by apt
            "/var/lib/rpm:/r",                       // the same for dnf on RHEL-likes
            "/etc/yum.repos.d:/y",                   // package sources dnf trusts
            "/home:/h",                              // users' ~/.ssh/authorized_keys
            "/srv/forge/apps/prod/db/data:/d",       // another environment's app
            "/srv/forge/apps/uat/api-other/data:/d", // a sibling app with a longer name
            "/opt/vendor:/o",                        // binaries of root services
            "/var/lib/postgresql:/p",                // another database's files
            "/srv/data/../../var/spool/cron:/c",     // `..` out of an approved root
        ] {
            let spec = container(&[v]);
            assert_eq!(privileged_mounts(&spec, &roots), vec![v.to_owned()], "{v}");
        }

        // The app's own folder and approved roots stay plain deploys.
        for v in ["/srv/forge/apps/uat/api/data:/data:ro", "/srv/forge/apps/uat/api:/app", "/srv/data/api:/d"] {
            assert!(privileged_mounts(&container(&[v]), &roots).is_empty(), "{v}");
        }

        // Without approved roots only the app folder is plain.
        assert_eq!(privileged_mounts(&container(&["/srv/data/api:/d"]), &[]).len(), 1);

        // A read-only `/etc` folder (issue #89) is privileged, even inside an approved root.
        let certs = "/etc/letsencrypt:/certs:ro";
        assert_eq!(privileged_mounts(&container(&[certs]), &["/etc".to_owned()]), vec![certs.to_owned()]);

        // A named volume is Docker storage, not a host folder: never privileged.
        assert!(privileged_mounts(&container(&["pgdata:/var/lib/postgresql/data"]), &[]).is_empty());

        // Native apps have no volumes.
        let native: AppSpec = serde_json::from_value(json!({
            "environment": "uat", "name": "api", "runtime": "systemd", "command": "x"
        }))
        .unwrap();
        assert!(privileged_mounts(&native, &roots).is_empty());
    }
}
