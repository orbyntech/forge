//! Whether a node has what a container service names: its Docker networks
//! and the addresses its ports are published on (D-331). Placing a service
//! warns about what is missing, a deploy refuses.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use forge_catalog::AppSpec;
use forge_catalog::docker_ops::DockerOp;
use forge_core::ServerId;
use forge_core::ports::{FabricRepository, ServerRepository};
use forge_proto::Command;
use forge_proto::messages::{CollectFacts, DockerAction};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mesh::fabric_ips;
use crate::node_rpc::NodeRpc;

/// How long a node may take to answer one question.
const ANSWER: Duration = Duration::from_secs(10);

/// What a service needs from the node it runs on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    pub networks: Vec<String>,
    pub addresses: Vec<IpAddr>,
    /// A port is published on the node's cluster network address.
    pub mesh_address: bool,
}

impl Needs {
    #[must_use]
    pub fn of(spec: &AppSpec) -> Self {
        let mut addresses: Vec<IpAddr> = spec
            .ports
            .iter()
            .filter_map(|p| forge_catalog::names::published_port(p)?.bind)
            .filter(|ip| !ip.is_loopback())
            .map(|ip| ip.to_canonical())
            .collect();
        addresses.sort_unstable();
        addresses.dedup();

        Self { networks: spec.networks.clone(), addresses, mesh_address: spec.wants_mesh_address() }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.networks.is_empty() && self.addresses.is_empty() && !self.mesh_address
    }
}

/// Something a service needs and the node does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum Gap {
    Network(String),
    Address(IpAddr),
    MeshAddress,
}

impl Gap {
    /// What to do about it on `node`.
    #[must_use]
    pub fn message(&self, node: &str) -> String {
        match self {
            Self::Network(n) => format!("{node} has no Docker network `{n}`: create it on that node first"),
            Self::Address(ip) => format!(
                "{node} has no address {ip}, which a port is published on: use `mesh:` for each node's own cluster \
                 network address, or leave the address out"
            ),
            Self::MeshAddress => format!(
                "{node} has no cluster network address, which a `mesh:` port is published on: add the node to a \
                 cluster with a network, or wait until the network is in sync there"
            ),
        }
    }
}

/// The name in a node's list of Docker networks.
#[derive(Debug, Deserialize)]
struct NetworkName {
    name: String,
}

/// The part of a node's facts this reads. Agents before 0.1.6 send no list.
#[derive(Debug, Deserialize)]
struct NodeAddresses {
    #[serde(default)]
    addresses: Option<Vec<IpAddr>>,
}

fn missing_networks(needs: &Needs, have: &[String]) -> Vec<Gap> {
    needs.networks.iter().filter(|n| !have.contains(n)).cloned().map(Gap::Network).collect()
}

fn missing_addresses(needs: &Needs, have: &[IpAddr]) -> Vec<Gap> {
    needs.addresses.iter().filter(|a| !have.contains(a)).copied().map(Gap::Address).collect()
}

/// Asks nodes what they have.
#[derive(Debug, Clone)]
pub struct NodeFit {
    pub rpc: NodeRpc,
    pub servers: Arc<dyn ServerRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
}

impl NodeFit {
    /// The cluster network address of `server`, while it is in sync there.
    pub async fn mesh_address(&self, server: ServerId) -> forge_core::DomainResult<Option<IpAddr>> {
        let node = self.servers.get_server(server).await?;
        let ips = fabric_ips(self.fabrics.as_ref(), node.workspace_id).await;

        Ok(ips.get(&server.to_string()).and_then(|ip| ip.parse().ok()))
    }

    /// What people call `server`.
    pub async fn name(&self, server: ServerId) -> forge_core::DomainResult<String> {
        let node = self.servers.get_server(server).await?;

        Ok(node.display_name.unwrap_or(node.hostname))
    }

    /// What `needs` names and `server` lacks. A question the node does not
    /// answer (offline, no Docker yet, an older agent) finds nothing missing:
    /// the deploy asks again and reports its own error.
    pub async fn gaps(&self, server: ServerId, principal: &str, needs: &Needs) -> forge_core::DomainResult<Vec<Gap>> {
        let mut out = Vec::new();

        if needs.mesh_address && self.mesh_address(server).await?.is_none() {
            out.push(Gap::MeshAddress);
        }

        if !needs.networks.is_empty()
            && let Some(have) = self.networks(server, principal).await
        {
            out.extend(missing_networks(needs, &have));
        }

        if !needs.addresses.is_empty()
            && let Some(have) = self.addresses(server, principal).await
        {
            out.extend(missing_addresses(needs, &have));
        }

        Ok(out)
    }

    async fn networks(&self, server: ServerId, principal: &str) -> Option<Vec<String>> {
        let op_json = serde_json::to_string(&DockerOp::Networks {}).ok()?;
        let answer = self.ask(server, principal, Command::DockerAction(DockerAction { op_json })).await?;
        let names: Vec<NetworkName> = serde_json::from_value(answer).ok()?;

        Some(names.into_iter().map(|n| n.name).collect())
    }

    async fn addresses(&self, server: ServerId, principal: &str) -> Option<Vec<IpAddr>> {
        let answer = self.ask(server, principal, Command::CollectFacts(CollectFacts {})).await?;
        let facts: NodeAddresses = serde_json::from_value(answer).ok()?;

        facts.addresses
    }

    async fn ask(&self, server: ServerId, principal: &str, command: Command) -> Option<Value> {
        match self.rpc.call(server, principal, command, ANSWER).await {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::debug!(%server, error = %e, "the node did not say what it has");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(ports: &[&str], networks: &[&str]) -> Needs {
        let spec: AppSpec = serde_json::from_value(serde_json::json!({
            "environment": "prod", "name": "web", "runtime": "container", "image": "nginx:1.28",
            "ports": ports, "networks": networks,
        }))
        .unwrap();

        Needs::of(&spec)
    }

    #[test]
    fn only_addresses_that_differ_per_node_are_needed() {
        assert!(needs(&["8080:80", "0.0.0.0:81:80", "127.0.0.1:82:80"], &[]).is_empty());

        let n = needs(&["192.0.2.7:8080:80", "192.0.2.7:8443:443", "mesh:9000:90"], &["shop"]);
        assert_eq!(n.addresses, ["192.0.2.7".parse::<IpAddr>().unwrap()]);
        assert!(n.mesh_address);
        assert_eq!(n.networks, ["shop"]);
    }

    #[test]
    fn what_the_node_lacks_is_named() {
        let n = needs(&["192.0.2.7:8080:80"], &["shop", "back"]);
        assert_eq!(missing_networks(&n, &["bridge".into(), "back".into()]), [Gap::Network("shop".into())]);
        assert_eq!(missing_addresses(&n, &["192.0.2.8".parse().unwrap()]).len(), 1);
        assert!(missing_addresses(&n, &["192.0.2.7".parse().unwrap()]).is_empty());

        let text = Gap::Network("shop".into()).message("lab-b");
        assert!(text.contains("lab-b") && text.contains("`shop`"), "{text}");
    }
}
