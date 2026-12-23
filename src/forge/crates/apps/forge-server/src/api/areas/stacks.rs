//! The stacks area's state: Compose stacks, Swarm stacks and their
//! secrets, configs and networks, and applying stack documents.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_core::Clock;
use forge_core::files::FileRepository;
use forge_core::ports::{
    ClusterRepository, FabricRepository, JobRepository, ServerRepository, ServiceRepository, SettingsRepository,
    TenancyRepository,
};
use forge_core::stacks::StackRepository;
use forge_core::tags::FactsRepository;
use forge_jobs::JobEngine;
use forge_secrets::Envelope;

use crate::api::vault::VaultUse;
use crate::state::AppState;
use forge_nodes::swarm::SwarmService;
use forge_stacks::swarm_stacks::SwarmStacks;

/// What the stacks handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct StacksState(Arc<StacksArea>);

/// The stacks area: the ports and services its handlers reach.
#[derive(Debug)]
pub struct StacksArea {
    pub clock: Arc<dyn Clock>,
    /// Submits the stack jobs.
    pub jobs: Arc<JobEngine>,
    /// Stacks, their revisions and node parts.
    pub stacks: Arc<dyn StackRepository>,
    /// Environments, for a stack's namespace.
    pub tenancy: Arc<dyn TenancyRepository>,
    /// Nodes, clusters, fabrics, file roots and facts, for planning.
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub files: Arc<dyn FileRepository>,
    pub facts: Arc<dyn FactsRepository>,
    /// Job records, for a finished logs job.
    pub job_records: Arc<dyn JobRepository>,
    /// Services, for the port a stack exposes.
    pub services: Arc<dyn ServiceRepository>,
    /// Settings, where stacks' tag watches live.
    pub settings: Arc<dyn SettingsRepository>,
    /// The server host's forge-dns addresses (`[dns] listen`), for plans.
    pub forge_dns: Vec<std::net::Ipv4Addr>,
    /// Vault item checks, for Swarm objects made from a vault item.
    pub vault: VaultUse,
    /// Opens stacks' sealed environments.
    pub envelope: Envelope,
    /// Stacks, secrets, configs and networks of Swarm clusters (D-171).
    pub swarm_stacks: Arc<SwarmStacks>,
    /// Cross-area: Swarm membership (nodes), to find a cluster's managers.
    pub swarm: Arc<SwarmService>,
    /// Cross-area: registry access (workloads), one of the four S11 ports.
    pub registries: Arc<dyn forge_core::registries::RegistryAccess>,
    /// Cross-area: ingress, for exposing a stack's port as a site.
    pub ingress: crate::api::areas::IngressState,
    /// Records stack deploys in the deployments feed.
    pub deploy_log: forge_deploy_log::DeployLog,
}

impl StacksState {
    /// Wraps the area.
    pub fn new(area: StacksArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for StacksState {
    type Target = StacksArea;

    fn deref(&self) -> &StacksArea {
        &self.0
    }
}

impl FromRef<AppState> for StacksState {
    fn from_ref(state: &AppState) -> Self {
        state.stacks.clone()
    }
}
