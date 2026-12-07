//! The stacks area's state: Compose stacks, Swarm stacks and their
//! secrets, configs and networks, and applying stack documents.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_secrets::Envelope;

use crate::platform::Platform;
use crate::state::AppState;
use crate::swarm::SwarmService;
use crate::swarm_stacks::SwarmStacks;

/// What the stacks handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct StacksState(Arc<StacksArea>);

/// The stacks area. Dereferences to the shared [`Platform`], whose store
/// access ends when the area moves into `forge-stacks` (S11).
#[derive(Debug)]
pub struct StacksArea {
    pub platform: Arc<Platform>,
    /// Opens stacks' sealed environments.
    pub envelope: Envelope,
    /// Stacks, secrets, configs and networks of Swarm clusters (D-171).
    pub swarm_stacks: Arc<SwarmStacks>,
    /// Cross-area: Swarm membership (nodes), to find a cluster's managers.
    pub swarm: Arc<SwarmService>,
    /// Cross-area: registry access (workloads), one of the four S11 ports.
    pub registries: Arc<crate::registries::RegistryService>,
    /// Cross-area: ingress, for exposing a stack's port as a site.
    pub ingress: crate::api::areas::IngressState,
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

impl Deref for StacksArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for StacksState {
    fn from_ref(state: &AppState) -> Self {
        state.stacks.clone()
    }
}
