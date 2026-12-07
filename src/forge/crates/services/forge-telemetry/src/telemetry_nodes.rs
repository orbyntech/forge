//! The nodes the telemetry area reads: the node a request names, every node
//! for the latest-sample list, and the peers a node probes in a
//! connectivity check with the address it dials for each. Authorization
//! stays with the caller: this lists candidates only.

use std::sync::Arc;

use forge_core::model::{AgentStatus, NodeRole, Server};
use forge_core::ports::{ServerRepository, SshEndpointRepository};
use forge_core::{DomainResult, ServerId};

/// Node lookups of the telemetry area.
#[derive(Debug)]
pub struct TelemetryNodes {
    servers: Arc<dyn ServerRepository>,
    ssh_endpoints: Arc<dyn SshEndpointRepository>,
    /// `host:port` of the control plane's agent endpoint, from its public
    /// agent URL; `None` when the URL has no usable authority.
    agent_endpoint: Option<String>,
}

impl TelemetryNodes {
    /// Peers read from `servers` and `ssh_endpoints`; `agent_url` is the
    /// control plane's public agent URL.
    #[must_use]
    pub fn new(
        servers: Arc<dyn ServerRepository>,
        ssh_endpoints: Arc<dyn SshEndpointRepository>,
        agent_url: &str,
    ) -> Self {
        Self { servers, ssh_endpoints, agent_endpoint: agent_endpoint(agent_url) }
    }

    /// One node.
    pub async fn node(&self, id: ServerId) -> DomainResult<Server> {
        self.servers.get_server(id).await
    }

    /// Every node.
    pub async fn nodes(&self) -> DomainResult<Vec<Server>> {
        self.servers.list_servers(None).await
    }

    /// Peers of `node`: the other members of its cluster plus the control
    /// node (which takes part in every cluster); for the control node, every
    /// other node. Revoked nodes are left out. Not filtered by permission.
    pub async fn candidates(&self, node: &Server) -> DomainResult<Vec<Server>> {
        let all = self.servers.list_servers(None).await?;

        Ok(all
            .into_iter()
            .filter(|s| {
                let member = node.role == NodeRole::Control
                    || s.role == NodeRole::Control
                    || (node.cluster_id.is_some() && s.cluster_id == node.cluster_id);

                s.id != node.id && member && s.status != AgentStatus::Revoked
            })
            .collect())
    }

    /// What a node dials to reach `peer`: `host:port` of its SSH endpoint,
    /// the control plane's agent endpoint, or its hostname.
    pub async fn target(&self, peer: &Server) -> DomainResult<String> {
        let target = match self.ssh_endpoints.get_ssh_endpoint(peer.id).await? {
            Some(e) if e.host.contains(':') => format!("[{}]:{}", e.host, e.port),
            Some(e) => format!("{}:{}", e.host, e.port),
            // Workers already reach the control plane at its agent endpoint.
            None if peer.role == NodeRole::Control => {
                self.agent_endpoint.clone().unwrap_or_else(|| peer.hostname.clone())
            }
            None => peer.hostname.clone(),
        };

        Ok(target)
    }
}

/// `https://forge-cp:3843/…` → `forge-cp:3843`.
fn agent_endpoint(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    Some(if authority.contains(':') && !authority.ends_with(']') {
        authority.to_owned()
    } else {
        format!("{authority}:443")
    })
}

#[cfg(test)]
mod tests {
    use forge_core::model::{SshEndpoint, Workspace};
    use forge_core::ports::TenancyRepository;
    use forge_core::{Timestamp, WorkspaceId};

    use super::*;

    fn node(ws: WorkspaceId, hostname: &str, role: NodeRole, status: AgentStatus) -> Server {
        Server {
            id: ServerId::new(),
            workspace_id: ws,
            environment_id: None,
            cluster_id: None,
            role,
            display_name: None,
            hostname: hostname.into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            agent_version: "0".into(),
            status,
            last_seen_at: None,
            cert_serial: None,
            cert_not_after: None,
            drained: false,
            created_at: Timestamp(0),
        }
    }

    /// A store with one workspace, and that workspace's id.
    async fn store(dir: &std::path::Path) -> (forge_store::Store, WorkspaceId) {
        let url = format!("sqlite://{}?mode=rwc", dir.join("t.db").display());
        let store = forge_store::Store::connect(&url).await.unwrap();
        let ws = Workspace { id: WorkspaceId::new(), name: "Lab".into(), slug: "lab".into(), created_at: Timestamp(1) };
        store.create_workspace(&ws).await.unwrap();

        (store, ws.id)
    }

    #[tokio::test]
    async fn peers_are_the_control_node_or_every_live_node() {
        let dir = tempfile::tempdir().unwrap();
        let (store, ws) = store(dir.path()).await;
        let cp = node(ws, "cp", NodeRole::Control, AgentStatus::Online);
        let w1 = node(ws, "w1", NodeRole::Worker, AgentStatus::Online);
        let w2 = node(ws, "w2", NodeRole::Worker, AgentStatus::Offline);
        let gone = node(ws, "gone", NodeRole::Worker, AgentStatus::Revoked);

        for s in [&cp, &w1, &w2, &gone] {
            store.create_server(s).await.unwrap();
        }

        let nodes = TelemetryNodes::new(Arc::new(store.clone()), Arc::new(store), "https://cp.example:3843/x");
        let names = |v: Vec<Server>| {
            let mut n: Vec<String> = v.into_iter().map(|s| s.hostname).collect();
            n.sort();
            n
        };

        assert_eq!(
            names(nodes.candidates(&w1).await.unwrap()),
            ["cp"],
            "a worker outside a cluster has the control node"
        );
        assert_eq!(names(nodes.candidates(&cp).await.unwrap()), ["w1", "w2"], "the control node has every live node");
    }

    #[tokio::test]
    async fn the_target_is_the_ssh_endpoint_then_the_agent_endpoint_then_the_hostname() {
        let dir = tempfile::tempdir().unwrap();
        let (store, ws) = store(dir.path()).await;
        let cp = node(ws, "cp", NodeRole::Control, AgentStatus::Online);
        let w1 = node(ws, "w1", NodeRole::Worker, AgentStatus::Online);
        let w6 = node(ws, "w6", NodeRole::Worker, AgentStatus::Online);

        for s in [&cp, &w1, &w6] {
            store.create_server(s).await.unwrap();
        }

        let endpoint = |server_id, host: &str| SshEndpoint {
            server_id,
            host: host.into(),
            port: 22,
            host_key_fingerprint: "SHA256:x".into(),
            updated_at: Timestamp(0),
        };
        store.put_ssh_endpoint(&endpoint(w1.id, "192.0.2.10")).await.unwrap();
        store.put_ssh_endpoint(&endpoint(w6.id, "2001:db8::6")).await.unwrap();

        let nodes = TelemetryNodes::new(Arc::new(store.clone()), Arc::new(store.clone()), "https://cp.example:3843/x");
        assert_eq!(nodes.target(&w1).await.unwrap(), "192.0.2.10:22");
        assert_eq!(nodes.target(&w6).await.unwrap(), "[2001:db8::6]:22");
        assert_eq!(nodes.target(&cp).await.unwrap(), "cp.example:3843", "the control plane's agent endpoint");

        let bare = node(ws, "bare", NodeRole::Worker, AgentStatus::Online);
        assert_eq!(nodes.target(&bare).await.unwrap(), "bare");

        let no_url = TelemetryNodes::new(Arc::new(store.clone()), Arc::new(store), "");
        assert_eq!(no_url.target(&cp).await.unwrap(), "cp", "no usable agent URL: the hostname");
    }

    #[test]
    fn agent_endpoints_default_to_port_443() {
        assert_eq!(agent_endpoint("https://cp.example/agent").as_deref(), Some("cp.example:443"));
        assert_eq!(agent_endpoint("https://[2001:db8::1]/").as_deref(), Some("[2001:db8::1]:443"));
        assert_eq!(agent_endpoint("https://user@cp.example/"), None);
    }
}
