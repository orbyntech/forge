//! Releases and deployments of services (#73).
//!
//! [`DeployService`] turns a `forge.deploy.yaml` (or an earlier release) into
//! an immutable [`Release`], plans its rollout with
//! [`forge_catalog::deploy::plan`] and starts the `deploy.rollout` job
//! ([`crate::jobs::deploy`]) under the service's deployment lock. Handlers in
//! `api/deployments.rs` authorize, call this and audit.
//!
//! What a rollout changes outside its job (endpoints on the edges, health
//! policies on the nodes) goes through [`RolloutEffects`], implemented next
//! to the API that owns those flows and wired in `state.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use forge_catalog::deploy::{self as cat, DeploymentDoc, Plan, PlanInput, PlanNode, RolloutPolicy, Slot};
use forge_catalog::ingress::site_targets;
use forge_catalog::placement::{Candidate, Count, PlaceError, Rules, select};
use forge_core::deploy::{
    Deployment, DeploymentKind, DeploymentRepository, DeploymentState, Release, ReleaseRepository, serving,
};
use forge_core::model::{AgentStatus, EnvVar, NewJob, Service, ServiceInstance};
use forge_core::ports::{ServerRepository, ServiceRepository, SettingsRepository, SiteRepository, TenancyRepository};
use forge_core::tags::{TagKind, TagRepository};
use forge_core::{
    AuthzContext, Clock, DeploymentId, DomainError, DomainResult, EntityKind, EntityRef, Principal, ReleaseId,
    ServerId, Timestamp, WorkspaceId,
};
use forge_ingress::sites::{EdgeCheck, EdgeFinding};
use serde::Serialize;
use serde_json::{Value, json};

pub mod approvals;
pub(crate) mod copies;
pub mod names_used;
pub mod port_notes;
pub mod strategy;

/// The rollout job's kind.
pub const ROLLOUT_KIND: &str = "deploy.rollout";
/// Most releases and deployments one list returns.
pub const MAX_LISTED: u32 = 200;

/// Edge traffic of some upstreams over a window (canary gates).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct TrafficSample {
    pub requests: u64,
    /// Answers with a 5xx status.
    pub errors: u64,
    /// 95th percentile of upstream time, ms (`None`: no timings).
    pub p95_ms: Option<u64>,
}

/// What a rollout changes outside its job.
#[async_trait]
pub trait RolloutEffects: Send + Sync + std::fmt::Debug {
    /// Re-applies every endpoint that routes to `app`, as whoever applied
    /// each last (each edge tests the configuration before reloading).
    /// Returns the endpoints' names.
    async fn reapply_endpoints(&self, app: forge_core::ServiceId) -> DomainResult<Vec<String>>;
    /// What the edges in front of `app` cannot do before traffic moves.
    async fn check_edges(&self, app: forge_core::ServiceId, check: EdgeCheck<'_>) -> DomainResult<Vec<EdgeFinding>>;
    /// Sends `app`'s health policy for the copy that serves on `server` now.
    async fn push_health(&self, app: forge_core::ServiceId, server: ServerId);
    /// Edge traffic (last minute, reports newer than `since`) to these
    /// copies of `app`.
    async fn traffic(
        &self,
        app: forge_core::ServiceId,
        copies: &[cat::Target],
        since: Timestamp,
    ) -> DomainResult<TrafficSample>;
}

/// Parses a deployment document's YAML (YAML 1.2, with limits on depth,
/// size and aliases, as compose files).
pub fn parse_yaml(text: &str) -> Result<Value, String> {
    forge_catalog::yaml::parse_document(text)
}

/// Reads a document: YAML, then the typed `forge/v1` schema.
pub fn read_document(yaml: &str, environment: Option<&str>) -> DomainResult<DeploymentDoc> {
    let v = parse_yaml(yaml).map_err(DomainError::Invalid)?;
    cat::parse(v, environment).map_err(|e| DomainError::Invalid(e.to_string()))
}

fn svc_ref(id: forge_core::ServiceId) -> EntityRef {
    EntityRef::new(EntityKind::Service, id)
}

/// A service with a release's spec and environment in place of its own.
#[must_use]
pub fn release_app(app: &Service, release: &Release) -> Service {
    let mut a = app.clone();
    a.spec = release.spec.clone();
    a.env = release.env.clone();

    if let Some(r) = release.spec.get("runtime").and_then(Value::as_str) {
        a.runtime = forge_core::model::ServiceRuntime::from_name(r);
    }

    a
}

/// A rollout ready to start (or to show, for a dry run).
#[derive(Debug, Clone)]
pub struct Prepared {
    pub app: Service,
    /// The service is created by this deployment.
    pub is_new: bool,
    pub release: Release,
    pub policy: RolloutPolicy,
    pub plan: Plan,
    /// Nodes the release runs on.
    pub nodes: Vec<ServerId>,
    /// Placements this deployment adds.
    pub added: Vec<ServerId>,
    /// Placements it removes once the rollout succeeded.
    pub removed: Vec<ServerId>,
    /// Node id → name, for the plan's descriptions.
    pub names: BTreeMap<String, String>,
    /// In a Docker Swarm cluster: the cluster and the Swarm plan, which
    /// replaces `plan`'s node steps.
    pub swarm: Option<SwarmRollout>,
}

/// A rollout in a Docker Swarm cluster (D-156).
#[derive(Debug, Clone)]
pub struct SwarmRollout {
    pub cluster: forge_core::ClusterId,
    pub plan: forge_catalog::swarm_rollout::SwarmPlan,
}

/// The plan as people read it.
#[derive(Debug, Clone, Serialize)]
pub struct PlanView {
    pub service: String,
    pub environment: String,
    pub creates_service: bool,
    pub release: i64,
    pub artifact: String,
    pub strategy: &'static str,
    pub slotted: bool,
    pub downtime: bool,
    pub nodes: Vec<String>,
    pub added_nodes: Vec<String>,
    pub removed_nodes: Vec<String>,
    pub steps: Vec<String>,
    pub notes: Vec<String>,
    pub plan: Plan,
}

impl Prepared {
    #[must_use]
    pub fn view(&self, environment: &str, next_number: i64) -> PlanView {
        let name = |s: &ServerId| self.names.get(&s.to_string()).cloned().unwrap_or_else(|| s.to_string());
        PlanView {
            service: self.app.name.clone(),
            environment: environment.to_owned(),
            creates_service: self.is_new,
            release: next_number,
            artifact: serde_json::from_value::<cat::ArtifactRef>(self.release.artifact.clone())
                .map(|a| a.label())
                .unwrap_or_default(),
            strategy: self.plan.strategy.as_str(),
            slotted: self.plan.slotted,
            downtime: self.plan.downtime,
            nodes: self.nodes.iter().map(name).collect(),
            added_nodes: self.added.iter().map(name).collect(),
            removed_nodes: self.removed.iter().map(name).collect(),
            steps: match &self.swarm {
                Some(sw) => sw.plan.steps.iter().map(forge_catalog::swarm_rollout::SwarmStep::describe).collect(),
                None => self.plan.steps.iter().map(|s| s.describe(&self.names)).collect(),
            },
            notes: self.notes(),
            plan: self.plan.clone(),
        }
    }
}

/// Who starts a deployment, and the authorizations the API already checked.
#[derive(Debug, Clone)]
pub struct Starter {
    pub principal: Principal,
    pub context: AuthzContext,
    /// Container volumes outside the app folder (need `stack.privileged`).
    pub privileged_mounts: Vec<String>,
}

#[derive(Debug)]
pub struct DeployService {
    /// Earlier jobs that approved privileged settings.
    pub job_records: Arc<dyn forge_core::ports::JobRepository>,
    pub files: Arc<dyn forge_core::files::FileRepository>,
    pub apps: Arc<dyn ServiceRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub tags: Arc<dyn TagRepository>,
    pub sites: Arc<dyn SiteRepository>,
    pub releases: Arc<dyn ReleaseRepository>,
    pub deploys: Arc<dyn DeploymentRepository>,
    /// Which services' ordinary deploys follow their strategy.
    pub settings: Arc<dyn SettingsRepository>,
    /// Swarm clusters plan their rollouts differently (D-156).
    pub swarm: Arc<forge_nodes::swarm::SwarmService>,
    pub clock: Arc<dyn Clock>,
}

impl DeployService {
    /// Prepares a release of `doc` in workspace `ws`: the service (existing
    /// or new), the snapshot, the nodes and the plan. Writes nothing.
    pub async fn prepare(
        &self,
        ws: WorkspaceId,
        doc: &DeploymentDoc,
        source: &str,
        principal: &Principal,
    ) -> DomainResult<Prepared> {
        let env_slug = &doc.metadata.environment;
        let ns = self
            .tenancy
            .list_environments(ws, None)
            .await?
            .into_iter()
            .find(|n| forge_nodes::names::environment_slug(&n.name) == *env_slug)
            .ok_or_else(|| DomainError::NotFound(format!("environment `{env_slug}`")))?;
        let existing = self.apps.list_services(Some(ns.id)).await?.into_iter().find(|a| a.name == doc.metadata.name);
        let runtime = runtime_name(doc.spec.runtime);

        if let Some(a) = &existing
            && a.runtime.as_str() != runtime
        {
            return Err(DomainError::Invalid(format!(
                "`{}` runs as a {}; a release cannot change it to a {runtime}",
                a.name, a.runtime
            )));
        }

        let now = self.clock.now();
        let app = existing.clone().unwrap_or_else(|| Service {
            id: forge_core::ServiceId::new(),
            workspace_id: ws,
            environment_id: ns.id,
            name: doc.metadata.name.clone(),
            runtime: forge_core::model::ServiceRuntime::from_name(runtime),
            spec: Value::Null,
            env: Vec::new(),
            created_by: principal.clone(),
            created_at: now,
            updated_at: now,
            version: 0,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        });
        let artifact = doc.spec.artifact.resolve(doc.spec.runtime).map_err(|e| DomainError::Invalid(e.to_string()))?;
        let policy = doc.policy().map_err(|e| DomainError::Invalid(e.to_string()))?;
        let spec = release_spec(doc, &forge_nodes::names::environment_slug(&ns.name), &artifact, existing.as_ref())?;
        let env = release_env(doc, existing.as_ref())?;
        let release = Release {
            id: ReleaseId::new(),
            service_id: app.id,
            workspace_id: ws,
            number: 0,
            spec,
            env,
            artifact: serde_json::to_value(&artifact).map_err(DomainError::internal)?,
            policy: serde_json::to_value(&policy).map_err(DomainError::internal)?,
            source: Some(source.to_owned()),
            source_sha256: Some(forge_secrets::crypto::sha256_hex(source.as_bytes())),
            description: doc.metadata.description.clone(),
            created_by: principal.clone(),
            created_at: now,
        };
        crate::jobs::app::build_spec(&release_app(&app, &release), None).map_err(DomainError::Invalid)?;

        if let Some(prepared) = self.swarm_prepared(&app, existing.is_none(), &release, &policy).await? {
            return Ok(prepared);
        }

        let current: Vec<ServerId> = self.apps.list_instances(app.id).await?.iter().map(|i| i.server_id).collect();

        let nodes = match &doc.spec.placement {
            Some(p) => self.place(ws, p, &current).await?,
            None if current.is_empty() => {
                return Err(DomainError::Invalid(
                    "the service runs on no node yet: add spec.placement (nodes or nodeSelector)".into(),
                ));
            }
            None => current.clone(),
        };

        let added = nodes.iter().copied().filter(|n| !current.contains(n)).collect();
        let removed = current.iter().copied().filter(|n| !nodes.contains(n)).collect();
        let (plan, names) = self.plan(&app, &release, &policy, &nodes).await?;

        Ok(Prepared {
            app,
            is_new: existing.is_none(),
            release,
            policy,
            plan,
            nodes,
            added,
            removed,
            names,
            swarm: None,
        })
    }

    /// In a Docker Swarm cluster, the swarm places the tasks: the plan is a
    /// [`SwarmPlan`](forge_catalog::swarm_rollout::SwarmPlan) and no node is
    /// added or removed (D-156). `None` outside Swarm clusters.
    async fn swarm_prepared(
        &self,
        app: &Service,
        is_new: bool,
        release: &Release,
        policy: &RolloutPolicy,
    ) -> DomainResult<Option<Prepared>> {
        let Some(cluster) = self.swarm.swarm_of_environment(app.environment_id).await? else { return Ok(None) };
        let runtime: forge_catalog::Runtime =
            serde_json::from_value(release.spec["runtime"].clone()).map_err(DomainError::internal)?;

        if runtime != forge_catalog::Runtime::Container {
            return Err(DomainError::Invalid("Docker Swarm clusters run container services only".into()));
        }

        // No Swarm settings in the release: Swarm's defaults (one replica).
        let settings: forge_catalog::swarm_service::SwarmSettings = match &release.spec["swarm"] {
            Value::Null => forge_catalog::swarm_service::SwarmSettings::default(),
            v => serde_json::from_value(v.clone()).map_err(|e| DomainError::Invalid(format!("swarm settings: {e}")))?,
        };

        // The slot serving now: a weighted slot, else the unslotted service
        // once a release went live, else nothing yet.
        let slots = self.deploys.list_slots(app.id).await?;
        let weighted = slots.iter().filter(|s| s.weight > 0).max_by_key(|s| s.weight).map(|s| s.slot.clone());
        let serving = match weighted {
            Some(s) => Some(s),
            None if self.deploys.current_release(app.id).await? > 0 => Some(String::new()),
            None => None,
        };

        let routed = self.sites.list_sites().await?.iter().any(|s| site_targets(&s.config, app.id));
        let input = forge_catalog::swarm_rollout::SwarmPlanInput {
            policy,
            replicas: settings.replicas,
            serving: serving.as_deref(),
            routed,
        };
        let swarm_plan = forge_catalog::swarm_rollout::plan(&input).map_err(DomainError::Invalid)?;
        let plan = Plan {
            strategy: swarm_plan.strategy,
            slotted: !swarm_plan.slot.is_empty(),
            steps: Vec::new(),
            downtime: swarm_plan.downtime,
            notes: vec!["Docker Swarm places the tasks on the swarm's nodes".into()],
            targets: Vec::new(),
        };

        Ok(Some(Prepared {
            app: app.clone(),
            is_new,
            release: release.clone(),
            policy: policy.clone(),
            plan,
            nodes: Vec::new(),
            added: Vec::new(),
            removed: Vec::new(),
            names: BTreeMap::new(),
            swarm: Some(SwarmRollout { cluster, plan: swarm_plan }),
        }))
    }

    /// Prepares a redeploy of release `number` (rollback, or again) on the
    /// service's current nodes.
    pub async fn prepare_release(&self, app: &Service, number: i64) -> DomainResult<Prepared> {
        let release = self
            .releases
            .release_by_number(app.id, number)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("release {number}")))?;

        self.prepare_here(app, release).await
    }

    /// Prepares `release` on the nodes `app` runs on now.
    async fn prepare_here(&self, app: &Service, release: Release) -> DomainResult<Prepared> {
        crate::jobs::app::build_spec(&release_app(app, &release), None).map_err(DomainError::Invalid)?;
        let policy: RolloutPolicy = serde_json::from_value(release.policy.clone()).map_err(DomainError::internal)?;
        if let Some(prepared) = self.swarm_prepared(app, false, &release, &policy).await? {
            return Ok(prepared);
        }

        let nodes: Vec<ServerId> = self.apps.list_instances(app.id).await?.iter().map(|i| i.server_id).collect();
        if nodes.is_empty() {
            return Err(DomainError::Invalid("the service runs on no node".into()));
        }

        let (plan, names) = self.plan(app, &release, &policy, &nodes).await?;

        Ok(Prepared {
            app: app.clone(),
            is_new: false,
            release,
            policy,
            plan,
            nodes,
            added: Vec::new(),
            removed: Vec::new(),
            names,
            swarm: None,
        })
    }

    /// The release a rollback goes to: `to`, or the one that served before
    /// the current one.
    pub async fn rollback_target(&self, app: &Service, to: Option<i64>) -> DomainResult<i64> {
        // 0 after an in-place deploy of another definition: then the last
        // release is one to go back to.
        let slots = self.deploys.list_slots(app.id).await?;
        let current = match slots.iter().max_by_key(|s| s.weight) {
            Some(s) => s.release_number,
            None => self.deploys.current_release(app.id).await?,
        };

        if let Some(n) = to {
            if n == current {
                return Err(DomainError::Invalid(format!("release {n} is already the current one")));
            }

            return Ok(n);
        }

        let older = self
            .deploys
            .list_deployments(app.id, MAX_LISTED)
            .await?
            .into_iter()
            .filter(|d| d.state == DeploymentState::Succeeded && d.release_number != current)
            .map(|d| d.release_number)
            .next();

        older.ok_or_else(|| DomainError::Invalid("there is no earlier release that ran".into()))
    }

    async fn plan(
        &self,
        app: &Service,
        release: &Release,
        policy: &RolloutPolicy,
        nodes: &[ServerId],
    ) -> DomainResult<(Plan, BTreeMap<String, String>)> {
        let slots = self.deploys.list_slots(app.id).await?;
        let instances = self.apps.list_instances(app.id).await?;
        let mut plan_nodes = Vec::with_capacity(nodes.len());
        let mut names = BTreeMap::new();

        for id in nodes {
            let server = self.servers.get_server(*id).await?;
            let name = server.display_name.clone().unwrap_or_else(|| server.hostname.clone());
            names.insert(id.to_string(), name.clone());

            let serving_now = match serving(&slots, *id) {
                Some(s) => Some(Slot::parse(&s.slot)),
                None => instances
                    .iter()
                    .find(|i| i.server_id == *id && i.status != forge_core::model::InstanceStatus::Pending)
                    .map(|_| None),
            };

            plan_nodes.push(PlanNode {
                server_id: id.to_string(),
                name,
                online: server.status == AgentStatus::Online,
                serving: serving_now,
            });
        }

        let spec = &release.spec;
        let runtime: forge_catalog::Runtime =
            serde_json::from_value(spec["runtime"].clone()).unwrap_or(forge_catalog::Runtime::Systemd);

        let has_ports = match runtime {
            forge_catalog::Runtime::Container => spec["ports"].as_array().is_some_and(|p| !p.is_empty()),
            _ => spec["listen_port"].as_u64().is_some(),
        };

        let routed = self.sites.list_sites().await?.iter().any(|s| site_targets(&s.config, app.id));
        let input = PlanInput { nodes: plan_nodes, policy: policy.clone(), runtime, routed, has_ports };
        let plan = cat::plan(&input).map_err(|e| DomainError::Invalid(e.0))?;

        Ok((plan, names))
    }

    /// Nodes for a `placement`: named nodes or every node of the
    /// workspace, filtered by tags, cut to `replicas` (nodes the service
    /// already runs on first, then online ones, then by name). Drained
    /// nodes are skipped (D-177); with `replicas`, offline nodes are too
    /// when enough online ones match. The placer is
    /// [`forge_catalog::placement::select`], shared with services files.
    async fn place(
        &self,
        ws: WorkspaceId,
        p: &cat::PlacementSpec,
        current: &[ServerId],
    ) -> DomainResult<Vec<ServerId>> {
        let servers: Vec<_> = self
            .servers
            .list_servers(Some(ws))
            .await?
            .into_iter()
            .filter(|s| s.status != AgentStatus::Revoked)
            .collect();
        let tags = self.tags.tags_of_kind(TagKind::Server).await?;
        let candidates: Vec<Candidate> = servers.iter().map(|s| candidate(s, &tags, current, None)).collect();
        let count = p.replicas.map_or(Count::All, Count::Replicas);
        let rules = Rules {
            nodes: &p.nodes,
            tags: &p.node_selector,
            count,
            spread: None,
            reserve_cpu_millis: 0,
            reserve_memory_mb: 0,
        };

        let picked = select(&candidates, &rules).map_err(|e| match e {
            PlaceError::UnknownNode(n) => DomainError::Invalid(format!("spec.placement.nodes: no node `{n}`")),
            PlaceError::NoneMatch => {
                DomainError::Invalid("no node matches spec.placement (drained nodes are skipped)".into())
            }
        })?;

        picked
            .iter()
            .map(|id| id.parse().map_err(|_| DomainError::internal("placement returned an unknown id")))
            .collect()
    }

    /// Writes the release (and a new service and its placements) and starts
    /// the rollout. `Conflict` when the service has a deployment running.
    pub async fn start(
        &self,
        mut prepared: Prepared,
        kind: DeploymentKind,
        who: &Starter,
        jobs: &forge_jobs::JobEngine,
    ) -> DomainResult<Deployment> {
        let app = &prepared.app;
        if self.deploys.active_deployment(app.id).await?.is_some() {
            return Err(DomainError::Conflict("the service already has a deployment running".into()));
        }

        if crate::jobs::app::adopted_unit(app).is_some() {
            return Err(DomainError::Conflict(crate::jobs::app::ADOPTED_UNIT_NO_DEPLOY.into()));
        }

        // A rollout runs side-by-side slots; the adopted container would
        // stay behind them (D-180).
        if app.adopted_from.is_some() {
            return Err(DomainError::Conflict(
                "this service still runs in the container it was adopted from; deploy it in place once first".into(),
            ));
        }

        let now = self.clock.now();

        if prepared.is_new {
            let mut a = release_app(app, &prepared.release);
            a.updated_at = now;
            self.apps.put_service(&a).await?;
            strategy::mark_new(self.settings.as_ref(), a.id, now).await?;
        }

        let swarm = prepared.swarm.clone();

        for server in &prepared.added {
            self.apps
                .put_instance(&ServiceInstance {
                    service_id: app.id,
                    server_id: *server,
                    role: forge_core::model::InstanceRole::Active,
                    status: forge_core::model::InstanceStatus::Pending,
                    state: None,
                    observed_at: None,
                    last_job_id: None,
                    last_error: None,
                    updated_at: now,
                    desired: forge_core::model::InstanceDesired::Running,
                    deployed_release: None,
                    exit_code: None,
                })
                .await?;
        }

        if prepared.release.number == 0 {
            prepared.release.number = match self.releases.create_release(&prepared.release).await {
                // Another release of the service took the number: once more.
                Err(DomainError::Conflict(_)) => self.releases.create_release(&prepared.release).await?,
                other => other?,
            };
        }

        let mut d = Deployment {
            id: DeploymentId::new(),
            service_id: app.id,
            workspace_id: app.workspace_id,
            release_id: prepared.release.id,
            release_number: prepared.release.number,
            from_release: self.deploys.current_release(app.id).await?,
            kind,
            strategy: prepared.plan.strategy.as_str().to_owned(),
            state: DeploymentState::Pending,
            request: None,
            job_id: None,
            plan: match &swarm {
                Some(sw) => serde_json::to_value(&sw.plan),
                None => serde_json::to_value(&prepared.plan),
            }
            .map_err(DomainError::internal)?,
            step: 0,
            step_times: Vec::new(),
            error: None,
            created_by: who.principal.clone(),
            created_at: now,
            updated_at: now,
            finished_at: None,
        };
        self.deploys.create_deployment(&d).await?;
        let privileged = !who.privileged_mounts.is_empty();
        let job = jobs
            .submit(NewJob {
                kind: ROLLOUT_KIND.into(),
                workspace_id: Some(app.workspace_id),
                // Privileged mounts need `stack.privileged`, held per environment.
                resource: if privileged {
                    EntityRef::new(EntityKind::Environment, app.environment_id)
                } else {
                    svc_ref(app.id)
                },
                principal: who.principal.clone(),
                context: who.context,
                idempotency_key: None,
                payload: json!({
                    "deployment_id": d.id,
                    // What an approval of these settings covers.
                    "service_id": app.id,
                    "server_ids": prepared.nodes,
                    "privileged_mounts": who.privileged_mounts,
                    "remove": prepared.removed,
                    "names": prepared.names,
                    "swarm_cluster": swarm.as_ref().map(|sw| sw.cluster),
                }),
                max_attempts: 3,
            })
            .await;

        match job {
            Ok(j) => {
                // The job runs already and saves its progress itself.
                self.deploys.set_deployment_job(d.id, j.id).await?;
                d.job_id = Some(j.id);
                Ok(d)
            }
            Err(e) => {
                // Not started: free the service again.
                d.state = DeploymentState::Failed;
                d.error = Some(e.to_string());
                d.finished_at = Some(self.clock.now());
                self.deploys.put_deployment(&d).await?;
                Err(e)
            }
        }
    }
}

/// `server` as the placer sees it: its tags (`key:value`, lowercase),
/// state, whether the service runs there, and its capacity when known.
#[must_use]
pub fn candidate(
    server: &forge_core::model::Server,
    tags: &std::collections::HashMap<String, Vec<String>>,
    current: &[ServerId],
    capacity: Option<(Option<u64>, Option<u64>)>,
) -> Candidate {
    let (cpu_millis, memory_mb) = capacity.unwrap_or((None, None));

    Candidate {
        id: server.id.to_string(),
        hostname: server.hostname.clone(),
        display_name: server.display_name.clone(),
        tags: tags.get(&server.id.to_string()).into_iter().flatten().map(|t| t.to_lowercase()).collect(),
        online: server.status == AgentStatus::Online,
        drained: server.drained,
        current: current.contains(&server.id),
        cpu_millis,
        memory_mb,
    }
}

fn runtime_name(r: forge_catalog::Runtime) -> &'static str {
    match r {
        forge_catalog::Runtime::Systemd => "systemd",
        forge_catalog::Runtime::Container => "container",
    }
}

/// The service spec a release carries: the template's fields, the runtime,
/// the environment's slug, the artifact's image and the health checks (the
/// document's, else the service's own). What happens when a node is lost
/// stays the service's choice unless the document names one.
fn release_spec(
    doc: &DeploymentDoc,
    ns_slug: &str,
    artifact: &cat::ArtifactRef,
    existing: Option<&Service>,
) -> DomainResult<Value> {
    let mut m = match cat::snake_keys(Value::Object(doc.spec.template.clone())) {
        Value::Object(m) => m,
        _ => serde_json::Map::new(),
    };

    m.insert("environment".into(), json!(ns_slug));
    m.insert("runtime".into(), json!(runtime_name(doc.spec.runtime)));

    if let Some(image) = artifact.image_ref() {
        m.insert("image".into(), json!(image));
    }

    let on_node_failure = crate::service_spec::ON_NODE_FAILURE;

    if let Some(v) = existing.and_then(|a| a.spec.get(on_node_failure)).filter(|v| !v.is_null()) {
        m.entry(on_node_failure).or_insert_with(|| v.clone());
    }

    let health = match &doc.spec.health.checks {
        Some(c) => Some(cat::snake_keys(c.clone())),
        None => existing.and_then(|a| a.spec.get("health").cloned()).filter(|h| !h.is_null()),
    };

    if let Some(h) = health {
        let policy: forge_catalog::health::HealthPolicy =
            serde_json::from_value(h.clone()).map_err(|e| DomainError::Invalid(format!("spec.health.checks: {e}")))?;

        if let Some(e) = policy.validate().into_iter().next() {
            return Err(DomainError::Invalid(format!("spec.health.checks.{}: {}", e.field, e.message)));
        }

        m.insert("health".into(), h);
    }

    Ok(Value::Object(m))
}

/// The environment a release carries: the document's plain variables and
/// the service's sealed values of the secrets it names.
fn release_env(doc: &DeploymentDoc, existing: Option<&Service>) -> DomainResult<Vec<EnvVar>> {
    let mut env: Vec<EnvVar> = doc
        .spec
        .env
        .iter()
        .map(|(k, v)| EnvVar { key: k.clone(), value: Some(v.clone()), secret: false, sealed: None })
        .collect();

    for key in &doc.spec.secrets {
        let found = existing
            .and_then(|a| a.env.iter().find(|e| e.key == *key && e.secret && e.sealed.is_some()))
            .ok_or_else(|| {
                DomainError::Invalid(format!(
                    "secret `{key}` is not set on the service: set it in the console (Service → Environment) first"
                ))
            })?;
        env.push(found.clone());
    }

    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_keeps_the_node_failure_policy_it_does_not_name() {
        let doc = |template: Value| -> DeploymentDoc {
            serde_json::from_value(json!({
                "apiVersion": "forge/v1", "kind": "Deployment",
                "metadata": { "name": "web", "environment": "prod" },
                "spec": { "runtime": "container", "artifact": { "image": "nginx:1.27" }, "template": template },
            }))
            .unwrap()
        };
        let mut stored = Service {
            id: forge_core::ServiceId::new(),
            workspace_id: WorkspaceId::new(),
            environment_id: forge_core::EnvironmentId::new(),
            name: "web".into(),
            runtime: forge_core::model::ServiceRuntime::from_name("container"),
            spec: json!({ "on_node_failure": "alert" }),
            env: Vec::new(),
            created_by: Principal::User(forge_core::UserId::new()),
            created_at: forge_core::Timestamp(0),
            updated_at: forge_core::Timestamp(0),
            version: 0,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };
        let policy = |d: &DeploymentDoc, s: &Service| {
            let artifact = d.spec.artifact.resolve(d.spec.runtime).unwrap();
            release_spec(d, "prod", &artifact, Some(s)).unwrap()["on_node_failure"].clone()
        };

        assert_eq!(policy(&doc(json!({})), &stored), "alert");
        assert_eq!(policy(&doc(json!({ "onNodeFailure": "move" })), &stored), "move");

        stored.spec = json!({});
        assert_eq!(policy(&doc(json!({})), &stored), Value::Null);
    }

    #[test]
    fn yaml_documents_are_bounded() {
        assert!(parse_yaml("").is_err());
        assert!(parse_yaml(&"a: 1\n".repeat(cat::MAX_DOC_BYTES)).is_err());
        let v = parse_yaml("apiVersion: forge/v1\nkind: Deployment\nflag: yes\n").unwrap();
        assert_eq!(v["flag"], "yes", "YAML 1.2: yes is a string");
    }
}
