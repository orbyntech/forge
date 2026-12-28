//! The remote-access area's state: tunnels and their grants, browser
//! terminals and container shells, the open remote sessions, and the Docker
//! endpoint on each node.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_core::Clock;
use forge_core::remote::RemoteConnector;
use forge_core::sign_in::SignInLiveness;
use forge_jobs::JobEngine;
use forge_ssh::SshUserCa;

use crate::config::TunnelSettings;
use crate::request_origin::OriginCheck;
use crate::state::AppState;
use forge_remote::container_exec::{ContainerShells, ExecStreams};
use forge_remote::docker_engine::DockerEngines;
use forge_remote::remote_nodes::RemoteNodes;
use forge_remote::remote_sessions::RemoteSessions;
use forge_remote::tunnel_links::TunnelLinks;
use forge_remote::tunnel_service::TunnelService;
use forge_remote::tunnel_targets::TunnelTargets;
use forge_remote::tunnels::Tunnels;

/// What the remote-access handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct RemoteState(Arc<Remote>);

/// The remote-access area: the `forge-remote` services and the handles its
/// handlers need. It holds no store.
#[derive(Debug)]
pub struct Remote {
    pub clock: Arc<dyn Clock>,
    /// `[tunnels]` from `forge.toml`, read once at start-up.
    pub tunnel_settings: TunnelSettings,
    /// The same-origin guard for the area's WebSockets and tunnels.
    pub origins: OriginCheck,
    /// Runs the Docker endpoint's enable and disable jobs.
    pub jobs: Arc<JobEngine>,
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
    /// Which accounts people may use on nodes (D-333).
    pub logins: Arc<forge_remote_policy::LoginPolicy>,
    /// Rules for commands and shells (D-336).
    pub rules: Arc<forge_remote_policy::rules::RulePolicy>,
    /// What waits for other people, and break-glass.
    pub approvals: Arc<forge_remote_policy::Approvals>,
    /// Names of people, groups and places.
    pub directory: Arc<forge_remote_policy::Directory>,
    pub authz: Arc<dyn forge_core::ports::Authorizer>,
    /// The record of terminals and their commands (D-325).
    pub command_log: Arc<forge_command_log::CommandLog>,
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

impl FromRef<AppState> for RemoteState {
    fn from_ref(state: &AppState) -> Self {
        state.remote.clone()
    }
}
