//! How a port tunnel's connections reach the node (D-091, #35 phase 2):
//! relayed, through a signed `TunnelOpen` the node answers by dialling
//! back, or direct, through a one-minute SSH certificate for the node's own
//! sshd. Authorization and audit stay with the caller.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use forge_core::model::SshEndpoint;
use forge_core::node_commands::{NodeCommands, QueueError};
use forge_core::tunnels::LOOPBACK;
use forge_core::{Clock, DomainError, ServerId};
use forge_proto::CommandSigner;
use forge_ssh::{IssuedCert, SshUserCa};

use crate::remote_nodes::RemoteNodes;
use crate::tunnels::{NodeStream, Tunnel, Tunnels};

/// Certificates for direct tunnels only need to outlive the SSH handshake.
pub const DIRECT_CERT_TTL: Duration = Duration::from_secs(60);
/// The node account direct tunnels log in as (the agent's
/// `ssh_principals::TUNNEL_USER`).
pub const TUNNEL_USER: &str = "forge-tunnel";
/// How long a connection waits for its node to dial back.
pub const DIAL_WAIT: Duration = Duration::from_secs(20);

/// Why a direct tunnel cannot use the node's SSH.
#[derive(Debug)]
pub enum DirectError {
    /// The node does not report `ssh_tunnel`.
    NotReady,
    /// The node has no SSH endpoint with a pinned host key.
    NoEndpoint,
    /// The tunnel's destination is not an address.
    NoAddress,
    /// A read failed, or the certificate could not be signed.
    Domain(DomainError),
}

impl From<DomainError> for DirectError {
    fn from(e: DomainError) -> Self {
        Self::Domain(e)
    }
}

/// Why a relayed connection did not reach the node.
#[derive(Debug)]
pub enum DialError {
    /// The command could not be queued for the node.
    NotQueued(QueueError),
    /// The node refused the command, with its reason.
    Node(String),
    /// The node did not dial back in time.
    NoAnswer,
}

/// A certificate for one direct connection, and where to use it.
#[derive(Debug)]
pub struct DirectCertificate {
    pub endpoint: SshEndpoint,
    pub cert: IssuedCert,
}

/// What [`TunnelLinks`] uses.
#[derive(Debug)]
pub struct LinkPorts {
    pub registry: Tunnels,
    pub nodes: Arc<RemoteNodes>,
    pub ssh_ca: Arc<SshUserCa>,
    pub signer: Arc<CommandSigner>,
    pub commands: Arc<dyn NodeCommands>,
    pub clock: Arc<dyn Clock>,
}

/// Opens tunnel connections to nodes.
#[derive(Debug)]
pub struct TunnelLinks {
    registry: Tunnels,
    nodes: Arc<RemoteNodes>,
    ssh_ca: Arc<SshUserCa>,
    signer: Arc<CommandSigner>,
    commands: Arc<dyn NodeCommands>,
    clock: Arc<dyn Clock>,
}

impl TunnelLinks {
    /// Links through `ports`.
    #[must_use]
    pub fn new(ports: LinkPorts) -> Self {
        let LinkPorts { registry, nodes, ssh_ca, signer, commands, clock } = ports;

        Self { registry, nodes, ssh_ca, signer, commands, clock }
    }

    /// The SSH endpoint direct tunnels to `server` use: the node must report
    /// `ssh_tunnel` (its sshd limits tunnel logins to one destination) and
    /// have an endpoint with a pinned host key.
    pub async fn direct_endpoint(&self, server: ServerId) -> Result<SshEndpoint, DirectError> {
        // Stored facts can predate the node's setup (they are refreshed daily
        // and on agent updates, which race the helper): ask the node once more.
        let mut is_ready = self.nodes.ssh_tunnel(server).await?;

        if !is_ready && self.registry.may_refresh_facts(server, self.clock.now()) {
            if let Err(e) = self.nodes.refresh_facts(server).await {
                tracing::debug!(error = %e, "facts refresh for a direct tunnel failed");
            }

            is_ready = self.nodes.ssh_tunnel(server).await?;
        }

        if !is_ready {
            return Err(DirectError::NotReady);
        }

        self.nodes.endpoint(server).await?.ok_or(DirectError::NoEndpoint)
    }

    /// A certificate for one direct connection of `t` that may only forward
    /// to its destination. Counts as activity on the tunnel.
    pub async fn certificate(&self, t: &Tunnel) -> Result<DirectCertificate, DirectError> {
        let endpoint = self.direct_endpoint(t.server_id).await?;
        let ip: IpAddr = t.target.dial_ip.parse().map_err(|_| DirectError::NoAddress)?;
        let principal = format!("forge.{}.{TUNNEL_USER}", t.server_id);
        let key_id = format!("forge-tunnel/{}/{ip}/{}", t.id, t.port);
        let cert = self.ssh_ca.issue_tunnel(&principal, &key_id, DIRECT_CERT_TTL)?;
        t.last_activity.store(self.clock.now().0, Ordering::Relaxed);

        Ok(DirectCertificate { endpoint, cert })
    }

    /// Asks the node to open one connection of `t`, signed for `principal`,
    /// and waits for it to dial back.
    pub async fn dial(&self, t: &Tunnel, principal: &str, idle_secs: u32) -> Result<NodeStream, DialError> {
        let now = self.clock.now();
        let (conn, token, node_rx) = self.registry.expect_dial(&t.id, t.server_id, now);
        let cmd = forge_proto::Command::TunnelOpen(forge_proto::messages::TunnelOpen {
            connection_id: conn,
            port: u32::from(t.port),
            // The signed copy of what this tunnel may reach: its one port.
            allowed_ports: vec![u32::from(t.port)],
            stream_token: token,
            idle_secs,
            expires_at_ms: t.expires_at.0,
            dial_ip: if t.target.dial_ip == LOOPBACK { String::new() } else { t.target.dial_ip.clone() },
        });
        let (body, signed) = self.signer.issue(&t.server_id.to_string(), principal, cmd, now, Duration::from_secs(60));

        self.commands.enqueue(t.server_id, &body.operation_id, signed.into()).map_err(DialError::NotQueued)?;

        // The node dials back, or reports why it could not.
        let mut node_rx = node_rx;
        let node = tokio::select! {
            r = tokio::time::timeout(DIAL_WAIT, &mut node_rx) => r.ok().and_then(Result::ok),
            res = self.commands.wait(&body.operation_id, DIAL_WAIT) => match res {
                Some(r) if !r.ok => return Err(DialError::Node(r.error)),
                _ => tokio::time::timeout(DIAL_WAIT, node_rx).await.ok().and_then(Result::ok),
            },
        };

        node.ok_or(DialError::NoAnswer)
    }
}
