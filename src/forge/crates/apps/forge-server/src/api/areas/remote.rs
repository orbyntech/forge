//! The remote-access area's state: tunnels and their grants, browser
//! terminals and container shells, the open remote sessions, and the Docker
//! endpoint on each node.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_core::remote::RemoteConnector;
use forge_core::sign_in::SignInLiveness;
use forge_ssh::SshUserCa;

use crate::api::remote_sessions::RemoteSessions;
use crate::container_exec::{ContainerShells, ExecStreams};
use crate::docker_engine::DockerEngines;
use crate::platform::Platform;
use crate::remote_nodes::RemoteNodes;
use crate::state::AppState;
use crate::tunnel_links::TunnelLinks;
use crate::tunnel_service::TunnelService;
use crate::tunnel_targets::TunnelTargets;
use crate::tunnels::Tunnels;

/// What the remote-access handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct RemoteState(Arc<Remote>);

/// The remote-access area. Dereferences to the shared [`Platform`], whose
/// store access ends when the area moves into `forge-remote` (S7).
#[derive(Debug)]
pub struct Remote {
    pub platform: Arc<Platform>,
    pub ssh: Arc<dyn RemoteConnector>,
    /// Whether a terminal's sign-in still holds.
    pub sign_ins: Arc<dyn SignInLiveness>,
    /// The nodes the area reads, and their SSH endpoints.
    pub nodes: Arc<RemoteNodes>,
    /// Signs short-lived user certificates for browser terminal sessions.
    pub ssh_ca: Arc<SshUserCa>,
    /// Open tunnels and connections waiting for their node.
    pub tunnels: Tunnels,
    /// Tunnel rows, grants and the owner checks of running tunnels.
    pub tunnel_service: Arc<TunnelService>,
    /// What tunnels and grants connect to.
    pub targets: Arc<TunnelTargets>,
    /// Opens tunnel connections: relayed through the node or direct SSH.
    pub links: Arc<TunnelLinks>,
    /// Open browser terminals and container shells.
    pub remote_sessions: RemoteSessions,
    /// Docker endpoints on the nodes.
    pub docker: Arc<DockerEngines>,
    /// Container shells waiting for their node to dial back (D-114).
    pub exec_streams: ExecStreams,
    /// Opens container shells through the agent link.
    pub container_shells: Arc<ContainerShells>,
}

impl RemoteState {
    /// Wraps the area.
    pub fn new(area: Remote) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for RemoteState {
    type Target = Remote;

    fn deref(&self) -> &Remote {
        &self.0
    }
}

impl Deref for Remote {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for RemoteState {
    fn from_ref(state: &AppState) -> Self {
        state.remote.clone()
    }
}
