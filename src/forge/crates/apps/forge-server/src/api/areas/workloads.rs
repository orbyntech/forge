//! The workloads area's state: services and their placement, releases and
//! rollouts, service files, adoption, registries, deploy webhooks, Docker
//! resources on nodes and the service-port catalogue.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_secrets::Envelope;

use crate::api::areas::{HealthState, NodesState, StacksState};
use crate::platform::Platform;
use crate::state::AppState;
use forge_nodes::swarm::SwarmService;

/// What the workloads handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct WorkloadsState(Arc<WorkloadsArea>);

/// The workloads area. Dereferences to the shared [`Platform`], whose store
/// access ends when the area moves into `forge-workloads` (S11).
#[derive(Debug)]
pub struct WorkloadsArea {
    pub platform: Arc<Platform>,
    /// Records the system's own audit events (webhook deliveries).
    pub audit: Arc<AuditLog>,
    /// Opens services' sealed environments.
    pub envelope: Envelope,
    /// Releases and deployments of services (#73).
    pub deploy: Arc<crate::deploy::DeployService>,
    /// The workspace's deployments feed and its counts over time.
    pub deploy_feed: Arc<dyn forge_core::deploy_feed::DeploymentFeed>,
    /// Records service deploys that are not release rollouts in the feed.
    pub deploy_log: forge_deploy_log::DeployLog,
    /// Environments and their services, for promote and redeploy.
    pub environments: forge_nodes::environments::Environments,
    /// Plans and applies Compose-format services files (D-178).
    pub service_files: Arc<crate::service_files::ServiceFiles>,
    /// Adopting a running container as a service (D-180).
    pub service_adopt: Arc<crate::service_adopt::AdoptService>,
    /// Docker images, volumes and networks on nodes (D-157).
    pub docker_resources: Arc<crate::docker_resources::DockerResources>,
    /// Read-only container operations on a node, answered without a job.
    pub container_reads: forge_nodes::container_reads::ContainerReads,
    /// Deploy webhooks (D-159).
    pub webhooks: Arc<crate::webhooks::WebhookService>,
    /// The service accounts deploy webhooks run as (`forge-identity`).
    pub webhook_run_as: Arc<forge_identity::webhook_run_as::WebhookRunAs>,
    /// Container registries and their sealed credentials (D-158).
    pub registries: Arc<crate::registries::RegistryService>,
    /// Stack planning: the ports stacks publish and the stack tag watch's
    /// redeploys (implemented by `forge-stacks`).
    pub stack_plans: Arc<dyn forge_core::stacks::StackPlans>,
    /// The service and stack tag watches' ports; the loop runs on them.
    pub tag_watch: crate::tag_watch::TagWatchPorts,
    /// Cross-area: takes unhealthy copies out of the endpoints (D-330).
    pub unhealthy: Arc<forge_ingress::unhealthy::UnhealthyCopies>,
    /// Cross-area: whether a node has what a service names (D-331).
    pub node_fit: forge_nodes::node_fit::NodeFit,
    /// Cross-area: Swarm membership (nodes), to deploy through a manager.
    pub swarm: Arc<SwarmService>,
    /// Cross-area: the analytics maps (telemetry), refreshed after an edit.
    pub analytics_maps: Arc<forge_telemetry::analytics_worker::MapsPublisher>,
    /// Cross-area: nodes, to install the runtimes a service needs and to
    /// run Swarm service actions.
    pub nodes: NodesState,
    /// Cross-area: stacks, to convert a service into a stack and to deploy
    /// a stack from a webhook.
    pub stacks: StacksState,
    /// Cross-area: health, to forget a deleted service's check secrets.
    pub health: HealthState,
}

impl WorkloadsState {
    /// Wraps the area.
    pub fn new(area: WorkloadsArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for WorkloadsState {
    type Target = WorkloadsArea;

    fn deref(&self) -> &WorkloadsArea {
        &self.0
    }
}

impl Deref for WorkloadsArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for WorkloadsState {
    fn from_ref(state: &AppState) -> Self {
        state.workloads.clone()
    }
}
