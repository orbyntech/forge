//! `stack.action`: deploys or operates one compose stack on one node (issue #7).
//!
//! Payload (no secrets): `{"stack_id", "server_id", "op", "revision",
//! "services", "pull", "action", "volumes", "service", "tail", "privileged"}`.
//! `op` is `deploy`, `service` (start/stop/restart/pull), `down`, `ps` or
//! `logs`. The dispatch step plans the stack again from the stored revision,
//! unseals the `.env` only into the signed command, and sends the node its
//! part; the node helper checks the policy again before running Compose.
//! Steps: dispatch → await_result → record (status, services registered as
//! services).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_catalog::stacks::{StackOp, interpolate, project_name, with_dependencies};
use forge_catalog::swarm::RegistryAuth;
use forge_core::files::FileRepository;
use forge_core::model::{AgentStatus, Service, ServiceInstance, StackJobOp, StackNodeStatus, StackServiceAction};
use forge_core::ports::{ClusterRepository, FabricRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::registries::image_host;
use forge_core::stacks::{Stack, StackNode, StackRepository};
use forge_core::{Action, Clock, ServerId, ServiceId, StackId, WorkspaceId};
use forge_jobs::{JobHandler, StepContext, StepError};
use forge_proto::messages::StackAction;
use forge_proto::{Command, CommandSigner};
use forge_secrets::Envelope;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::stacks::{Deps, node_part, ns_slug, open_env, parse_compose, plan, stack_dir};

/// The job kind.
pub const KIND: &str = "stack.action";

const COMMAND_TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Deserialize)]
pub struct Payload {
    pub stack_id: StackId,
    pub server_id: ServerId,
    pub op: StackJobOp,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub pull: bool,
    #[serde(default)]
    pub action: StackServiceAction,
    #[serde(default)]
    pub volumes: bool,
    #[serde(default)]
    pub service: String,
    #[serde(default)]
    pub tail: u32,
    /// Submitted with `stack.privileged` (re-authorized at every step).
    #[serde(default)]
    pub privileged: bool,
    /// `deploy` by a tag watch: image (as interpolated) → digest it read;
    /// those images run as `image@digest` (D-204). Empty in older jobs.
    #[serde(default)]
    pub pins: std::collections::BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct StackJob {
    pub hub: Arc<dyn forge_core::node_commands::NodeCommands>,
    pub signer: Arc<CommandSigner>,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub files: Arc<dyn FileRepository>,
    pub facts: Arc<dyn forge_core::tags::FactsRepository>,
    /// `[dns] listen` addresses (the second resolver tier).
    pub forge_dns: Vec<std::net::Ipv4Addr>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub stacks: Arc<dyn StackRepository>,
    pub apps: Arc<dyn ServiceRepository>,
    pub envelope: Envelope,
    pub clock: Arc<dyn Clock>,
    /// Credentials for the registries serving the stack's images (D-158).
    pub registries: Arc<dyn forge_core::registries::RegistryAccess>,
}

/// The `image` of each service of `tree` that `keep` accepts.
fn images_of(tree: &Value, keep: impl Fn(&str) -> bool) -> Vec<String> {
    let Some(services) = tree.get("services").and_then(Value::as_object) else { return Vec::new() };

    services
        .iter()
        .filter(|(name, _)| keep(name))
        .filter_map(|(_, svc)| svc.get("image").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

/// Sets the `image` of each service of the node's `compose` part whose
/// interpolated image (in `interpolated`) has a pin to `image@digest`.
/// The literal replaces any `${VAR}` in it, so the node runs that digest.
fn pin_images(compose: &mut Value, interpolated: &Value, pins: &std::collections::BTreeMap<String, String>) {
    if pins.is_empty() {
        return;
    }

    let Some(services) = compose.get_mut("services").and_then(Value::as_object_mut) else { return };

    for (name, svc) in services.iter_mut() {
        let Some(image) = interpolated["services"][name]["image"].as_str() else { continue };
        let Some(digest) = pins.get(image) else { continue };

        svc["image"] = json!(forge_core::registries::pin_image(image, digest));
    }
}

fn payload(ctx: &StepContext) -> Result<Payload, StepError> {
    serde_json::from_value(ctx.job.payload.clone()).map_err(|e| StepError::Fatal(format!("bad payload: {e}")))
}

fn retry(e: impl std::fmt::Display) -> StepError {
    StepError::Retryable(e.to_string())
}

fn fatal(e: impl std::fmt::Display) -> StepError {
    StepError::Fatal(e.to_string())
}

/// Node status while an operation runs.
fn busy(p: &Payload) -> Option<StackNodeStatus> {
    match (&p.op, &p.action) {
        (StackJobOp::Deploy, _) => Some(StackNodeStatus::Deploying),
        (StackJobOp::Down, _) => Some(StackNodeStatus::Removing),
        (StackJobOp::Service, StackServiceAction::Stop) => Some(StackNodeStatus::Stopping),
        (StackJobOp::Service, StackServiceAction::Start | StackServiceAction::Restart) => {
            Some(StackNodeStatus::Starting)
        }
        (StackJobOp::Service, StackServiceAction::Pull) => Some(StackNodeStatus::Pulling),
        _ => None,
    }
}

impl StackJob {
    fn deps(&self) -> Deps<'_> {
        Deps {
            servers: self.servers.as_ref(),
            clusters: self.clusters.as_ref(),
            fabrics: self.fabrics.as_ref(),
            files: self.files.as_ref(),
            facts: self.facts.as_ref(),
            forge_dns: self.forge_dns.clone(),
        }
    }

    /// The credentials of the Forge registries serving `images`, one per
    /// registry host. Resolved at dispatch and sent only in the signed
    /// command, never stored in the job.
    async fn registry_auths(&self, ws: WorkspaceId, images: &[String]) -> Result<Vec<RegistryAuth>, StepError> {
        let mut hosts = BTreeSet::new();
        let mut auths = Vec::new();

        for image in images {
            if !hosts.insert(image_host(image)) {
                continue;
            }

            if let Some(a) = self.registries.auth_header(ws, image).await.map_err(retry)? {
                auths.push(RegistryAuth(a.0));
            }
        }

        Ok(auths)
    }

    /// The images deployed on this node (for `pull`): as recorded by the
    /// deploy, else (parts deployed before that) the deployed revision with
    /// the stack's current `.env`.
    async fn deployed_images(&self, p: &Payload, stack: &Stack) -> Result<Vec<String>, StepError> {
        let Some(node) = self.node(p).await? else { return Ok(Vec::new()) };

        if let Some(images) = node.images {
            return Ok(images);
        }

        let Some(rev) = self.stacks.get_revision(stack.id, node.revision).await.map_err(retry)? else {
            return Ok(Vec::new());
        };

        let env = open_env(&self.envelope, stack.id, stack.env_sealed.as_deref()).map_err(fatal)?;
        let tree = parse_compose(&rev.content).map_err(fatal)?;
        let tree = interpolate(&tree, &env).map_err(fatal)?;

        Ok(images_of(&tree, |s| node.services.iter().any(|n| n == s)))
    }

    async fn load(&self, p: &Payload) -> Result<(Stack, String), StepError> {
        let stack = self
            .stacks
            .get_stack(p.stack_id)
            .await
            .map_err(retry)?
            .ok_or_else(|| fatal("the stack no longer exists"))?;
        let ns = self.tenancy.get_environment(stack.environment_id).await.map_err(retry)?;

        Ok((stack, ns_slug(&ns.name)))
    }

    async fn node(&self, p: &Payload) -> Result<Option<StackNode>, StepError> {
        Ok(self.stacks.list_nodes(p.stack_id).await.map_err(retry)?.into_iter().find(|n| n.server_id == p.server_id))
    }

    async fn set_status(
        &self,
        p: &Payload,
        ctx: &StepContext,
        status: Option<StackNodeStatus>,
        error: Option<String>,
    ) -> Result<(), StepError> {
        let now = self.clock.now();
        let mut n = self.node(p).await?.unwrap_or(StackNode {
            stack_id: p.stack_id,
            server_id: p.server_id,
            services: Vec::new(),
            selected: Vec::new(),
            revision: 0,
            status: StackNodeStatus::Pending,
            state: json!([]),
            last_job_id: None,
            last_error: None,
            updated_at: now,
            images: None,
        });

        if let Some(s) = status {
            n.status = s;
        }

        n.last_error = error;
        n.last_job_id = Some(ctx.job.id);
        n.updated_at = now;

        self.stacks.put_node(&n).await.map_err(retry)
    }

    /// A deploy the node rejected: Compose may have created some containers
    /// (an image pull or a health check failed later), so the node keeps the
    /// planned service names. Logs, start/stop, refresh and down then work on
    /// what is there; the deployed revision and the services stay as they were.
    async fn deploy_failed(&self, p: &Payload, ctx: &StepContext, error: &str) -> Result<(), StepError> {
        self.set_status(p, ctx, Some(StackNodeStatus::Failed), Some(error.to_owned())).await?;
        let planned: Vec<String> =
            ctx.state_value("services").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let Some(mut n) = self.node(p).await? else { return Ok(()) };
        let mut changed = false;

        for s in planned {
            if !n.services.contains(&s) {
                n.services.push(s);
                changed = true;
            }
        }

        if changed {
            self.stacks.put_node(&n).await.map_err(retry)?;
        }

        Ok(())
    }

    /// The operation for the node, the services of its part and (for a
    /// deploy) the resolved images it runs.
    async fn build_op(&self, p: &Payload) -> Result<(StackOp, Vec<String>, Vec<String>), StepError> {
        let (stack, ns) = self.load(p).await?;
        let project = project_name(&ns, &stack.name);
        let dir = stack_dir(stack.dir.as_deref(), &ns, &stack.name);

        let op = match &p.op {
            StackJobOp::Deploy => {
                let rev = self
                    .stacks
                    .get_revision(stack.id, p.revision)
                    .await
                    .map_err(retry)?
                    .ok_or_else(|| fatal(format!("revision {} not found", p.revision)))?;
                let env = open_env(&self.envelope, stack.id, stack.env_sealed.as_deref()).map_err(fatal)?;
                let pl = plan(
                    &self.deps(),
                    stack.workspace_id,
                    stack.default_server,
                    &ns,
                    &stack.name,
                    stack.dir.as_deref(),
                    &rev.content,
                    &env,
                    p.privileged,
                )
                .await
                .map_err(fatal)?;
                pl.report.ensure(p.privileged).map_err(fatal)?;
                let node = pl
                    .node(p.server_id)
                    .ok_or_else(|| fatal(format!("revision {} has no services on this node", p.revision)))?;

                // Ticked services on this node plus everything they depend on.
                let wanted: Vec<String> = p.services.iter().filter(|s| node.services.contains(*s)).cloned().collect();

                let selected: Vec<String> = if p.services.is_empty() {
                    Vec::new()
                } else {
                    with_dependencies(&pl.interpolated, &wanted)
                        .into_iter()
                        .filter(|s| node.services.contains(s))
                        .collect()
                };

                if !p.services.is_empty() && selected.is_empty() {
                    return Err(fatal("none of the chosen services runs on this node"));
                }

                let mut part =
                    node_part(&pl, node, &ns, &stack.name, stack.dir.as_deref(), &env, p.privileged).map_err(fatal)?;
                pin_images(&mut part.compose, &pl.interpolated, &p.pins);
                let all: Vec<String> = node.services.iter().cloned().collect();
                let images: Vec<String> = images_of(&pl.interpolated, |s| node.services.contains(s))
                    .into_iter()
                    .map(|i| p.pins.get(&i).map_or(i.clone(), |d| forge_core::registries::pin_image(&i, d)))
                    .collect();
                let registry_auths = self.registry_auths(stack.workspace_id, &images).await?;
                let op = StackOp::Deploy { part: Box::new(part), services: selected, pull: p.pull, registry_auths };

                return Ok((op, all, images));
            }
            StackJobOp::Service => {
                let registry_auths = if p.action == StackServiceAction::Pull {
                    let images = self.deployed_images(p, &stack).await?;

                    self.registry_auths(stack.workspace_id, &images).await?
                } else {
                    Vec::new()
                };

                StackOp::Service {
                    project,
                    dir,
                    action: p.action.as_str().to_owned(),
                    services: p.services.clone(),
                    registry_auths,
                }
            }
            StackJobOp::Down => StackOp::Down { project, dir, volumes: p.volumes },
            StackJobOp::Ps => StackOp::Ps { project, dir },
            StackJobOp::Logs => StackOp::Logs { project, dir, service: p.service.clone(), tail: p.tail },
            other @ StackJobOp::Other(_) => return Err(fatal(format!("unknown stack operation `{other}`"))),
        };

        Ok((op, Vec::new(), Vec::new()))
    }

    async fn dispatch(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let p = payload(ctx)?;
        let server = self.servers.get_server(p.server_id).await.map_err(fatal)?;
        if server.status == AgentStatus::Revoked {
            return Err(fatal("server is revoked"));
        }

        let (op, services, images) = match self.build_op(&p).await {
            Ok(x) => x,
            Err(e) => {
                if p.op == StackJobOp::Deploy {
                    let msg = match &e {
                        StepError::Fatal(m) | StepError::Retryable(m) => m.clone(),
                    };

                    self.set_status(&p, ctx, Some(StackNodeStatus::Failed), Some(msg)).await?;
                }

                return Err(e);
            }
        };

        op.validate().map_err(fatal)?;
        ctx.set_state("services", json!(services));

        if p.op == StackJobOp::Deploy {
            ctx.set_state("images", json!(images));
        }

        let op_json = serde_json::to_string(&op).map_err(fatal)?;
        let (body, signed) = self.signer.issue(
            &p.server_id.to_string(),
            &ctx.job.principal.to_string(),
            Command::StackAction(StackAction { op_json }),
            self.clock.now(),
            COMMAND_TTL,
        );
        self.hub
            .enqueue(p.server_id, &body.operation_id, signed.into())
            .map_err(|e| StepError::Retryable(e.to_string()))?;
        ctx.set_state("operation_id", json!(body.operation_id));

        if let Some(b) = busy(&p) {
            self.set_status(&p, ctx, Some(b), None).await?;
        }

        Ok(())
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

        let wait = match p.op {
            StackJobOp::Deploy | StackJobOp::Down => Duration::from_secs(35 * 60),
            StackJobOp::Service if p.action == StackServiceAction::Pull => Duration::from_secs(35 * 60),
            _ => Duration::from_secs(150),
        };

        let result = self.hub.wait(&op, wait).await.ok_or_else(|| retry("the node did not report a result in time"))?;
        if !result.ok {
            if p.op == StackJobOp::Deploy {
                self.deploy_failed(&p, ctx, &result.error).await?;
            } else if busy(&p).is_some() {
                self.set_status(&p, ctx, Some(StackNodeStatus::Deployed), Some(result.error.clone())).await?;
            }

            return Err(StepError::Fatal(result.error));
        }

        let out: Value = serde_json::from_str(&result.output).unwrap_or(Value::Null);
        ctx.set_state("output", out);

        Ok(())
    }

    async fn record(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let p = payload(ctx)?;
        let out = ctx.state_value("output").cloned().unwrap_or(Value::Null);
        let now = self.clock.now();

        match p.op {
            StackJobOp::Logs => Ok(()),
            StackJobOp::Down => {
                self.stacks.delete_node(p.stack_id, p.server_id).await.map_err(retry)?;
                self.deregister(&p).await
            }
            StackJobOp::Deploy => {
                let services: Vec<String> = ctx
                    .state_value("services")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let state = out.get("services").cloned().unwrap_or(json!([]));
                let node = StackNode {
                    stack_id: p.stack_id,
                    server_id: p.server_id,
                    services: services.clone(),
                    selected: p.services.clone(),
                    revision: p.revision,
                    status: StackNodeStatus::Deployed,
                    state: state.clone(),
                    last_job_id: Some(ctx.job.id),
                    last_error: None,
                    updated_at: now,
                    images: ctx.state_value("images").and_then(|v| serde_json::from_value(v.clone()).ok()),
                };
                self.stacks.put_node(&node).await.map_err(retry)?;

                if let Some(mut s) = self.stacks.get_stack(p.stack_id).await.map_err(retry)? {
                    if s.deployed_revision != p.revision {
                        // Only this column: rewriting the whole row could undo an
                        // edit saved while the deploy ran, and must not change the
                        // edit version (`updated_at`) editors compare.
                        self.stacks.set_deployed_revision(p.stack_id, p.revision).await.map_err(retry)?;
                        s.deployed_revision = p.revision;
                    }

                    self.register(&s, &p, &services, &state, ctx).await?;
                }

                Ok(())
            }
            _ => {
                // `service` and `ps`: refresh the reported state.
                let Some(mut n) = self.node(&p).await? else { return Ok(()) };

                if let Some(s) = out.get("services") {
                    n.state = s.clone();
                }

                if busy(&p).is_some() {
                    n.status = StackNodeStatus::Deployed;
                }

                n.last_error = None;
                n.last_job_id = Some(ctx.job.id);
                n.updated_at = now;
                self.stacks.put_node(&n).await.map_err(retry)?;

                if let Some(s) = self.stacks.get_stack(p.stack_id).await.map_err(retry)? {
                    self.sync_states(&s, &p, &n.state).await?;
                }

                Ok(())
            }
        }
    }

    /// Services registered from this stack, by service name.
    async fn registered(&self, stack: &Stack) -> Result<Vec<Service>, StepError> {
        Ok(self
            .apps
            .list_services(Some(stack.environment_id))
            .await
            .map_err(retry)?
            .into_iter()
            .filter(|a| {
                a.runtime == forge_core::model::ServiceRuntime::ComposeService && a.spec["stack_id"] == json!(stack.id)
            })
            .collect())
    }

    /// Registers each service of this node as a service (runtime
    /// `compose-service`) placed on the node.
    async fn register(
        &self,
        stack: &Stack,
        p: &Payload,
        services: &[String],
        state: &Value,
        ctx: &StepContext,
    ) -> Result<(), StepError> {
        let now = self.clock.now();
        let existing = self.registered(stack).await?;

        for svc in services {
            let reported = service_state(state, svc);
            let spec = json!({
                "stack": stack.name,
                "stack_id": stack.id,
                "service": svc,
                "image": reported.as_ref().and_then(|r| r["image"].as_str()),
                "ports": reported.as_ref().map(|r| r["ports"].clone()).unwrap_or(json!([])),
            });

            let app = match existing.iter().find(|a| a.spec["service"] == json!(svc)) {
                Some(a) => {
                    let mut a = a.clone();
                    a.spec = spec;
                    a.updated_at = now;
                    a
                }
                None => Service {
                    id: ServiceId::new(),
                    workspace_id: stack.workspace_id,
                    environment_id: stack.environment_id,
                    name: format!("{}-{svc}", stack.name),
                    runtime: forge_core::model::ServiceRuntime::ComposeService,
                    spec,
                    env: Vec::new(),
                    created_by: ctx.job.principal.clone(),
                    created_at: now,
                    updated_at: now,
                    version: 0,
                    source: String::new(),
                    secrets_changed_at: None,
                    adopted_from: None,
                    adopted_id: None,
                },
            };

            self.apps.put_service(&app).await.map_err(retry)?;
            self.apps
                .put_instance(&ServiceInstance {
                    service_id: app.id,
                    server_id: p.server_id,
                    role: forge_core::model::InstanceRole::Active,
                    status: forge_core::model::InstanceStatus::Deployed,
                    state: reported.as_ref().and_then(|r| r["state"].as_str()).map(str::to_owned),
                    last_job_id: Some(ctx.job.id),
                    last_error: None,
                    updated_at: now,
                    desired: forge_core::model::InstanceDesired::Running,
                    deployed_release: None,
                    exit_code: None,
                })
                .await
                .map_err(retry)?;
        }

        // Services no longer in this node's part leave it.
        let keep: BTreeSet<&String> = services.iter().collect();

        for a in existing {
            let svc = a.spec["service"].as_str().unwrap_or_default().to_owned();
            if !keep.contains(&svc) {
                self.remove_instance(&a, p.server_id).await?;
            }
        }

        Ok(())
    }

    async fn sync_states(&self, stack: &Stack, p: &Payload, state: &Value) -> Result<(), StepError> {
        for a in self.registered(stack).await? {
            let svc = a.spec["service"].as_str().unwrap_or_default();

            let Some(mut i) =
                self.apps.list_instances(a.id).await.map_err(retry)?.into_iter().find(|i| i.server_id == p.server_id)
            else {
                continue;
            };

            i.state = service_state(state, svc).and_then(|r| r["state"].as_str().map(str::to_owned));
            i.updated_at = self.clock.now();
            self.apps.put_instance(&i).await.map_err(retry)?;
        }

        Ok(())
    }

    async fn remove_instance(&self, a: &Service, server: ServerId) -> Result<(), StepError> {
        self.apps.delete_instance(a.id, server).await.map_err(retry)?;

        if self.apps.list_instances(a.id).await.map_err(retry)?.is_empty() {
            self.apps.delete_service(a.id).await.map_err(retry)?;
        }

        Ok(())
    }

    async fn deregister(&self, p: &Payload) -> Result<(), StepError> {
        let Some(stack) = self.stacks.get_stack(p.stack_id).await.map_err(retry)? else { return Ok(()) };

        for a in self.registered(&stack).await? {
            self.remove_instance(&a, p.server_id).await?;
        }

        Ok(())
    }
}

/// The reported `ps` entry of one service.
fn service_state(state: &Value, service: &str) -> Option<Value> {
    state.as_array()?.iter().find(|s| s["service"] == service).cloned()
}

#[async_trait]
impl JobHandler for StackJob {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn steps(&self) -> &'static [&'static str] {
        &["dispatch", "await_result", "record"]
    }

    fn required_action(&self, payload: &Value) -> Action {
        if payload.get("privileged").and_then(Value::as_bool) == Some(true) {
            return Action::StackPrivileged;
        }

        match payload.get("op").and_then(Value::as_str) {
            Some("ps" | "logs") => Action::View,
            _ => Action::StackManage,
        }
    }

    async fn run_step(&self, index: usize, ctx: &mut StepContext) -> Result<(), StepError> {
        match index {
            0 => self.dispatch(ctx).await,
            1 => self.await_result(ctx).await,
            _ => self.record(ctx).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_and_actions_follow_the_operation() {
        let p = |op: &str, action: &str| Payload {
            stack_id: StackId::new(),
            server_id: ServerId::new(),
            op: StackJobOp::from_name(op),
            revision: 1,
            services: Vec::new(),
            pull: false,
            action: StackServiceAction::from_name(action),
            volumes: false,
            service: String::new(),
            tail: 0,
            privileged: false,
            pins: Default::default(),
        };
        assert_eq!(busy(&p("deploy", "")), Some(StackNodeStatus::Deploying));
        assert_eq!(busy(&p("service", "stop")), Some(StackNodeStatus::Stopping));
        assert_eq!(busy(&p("ps", "")), None);
        let st = json!([{ "service": "web", "state": "running" }]);
        assert_eq!(service_state(&st, "web").unwrap()["state"], "running");
        assert!(service_state(&st, "db").is_none());
    }

    #[test]
    fn pins_replace_tagged_images_in_the_part() {
        let d = format!("sha256:{}", "b".repeat(64));
        let mut part = json!({ "services": {
            "web": { "image": "ghcr.io/acme/web:${TAG}" },
            "db": { "image": "postgres:16" },
        }});
        let interpolated = json!({ "services": {
            "web": { "image": "ghcr.io/acme/web:1.2" },
            "db": { "image": "postgres:16" },
        }});
        let pins = std::collections::BTreeMap::from([("ghcr.io/acme/web:1.2".to_owned(), d.clone())]);
        pin_images(&mut part, &interpolated, &pins);
        assert_eq!(part["services"]["web"]["image"], json!(format!("ghcr.io/acme/web:1.2@{d}")));
        assert_eq!(part["services"]["db"]["image"], "postgres:16", "unpinned images stay");
    }
}
