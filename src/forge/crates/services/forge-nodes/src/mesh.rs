//! The cluster container network as planning sees it: which nodes of a
//! workspace have their fabric part up, what their agents can do, and
//! whether a node's containers join the cluster network. Used by stack
//! planning and by the service jobs.

use std::collections::HashMap;

use forge_catalog::fabric::{Lease, LeaseKind, interface_name, network_name};
use forge_core::ports::FabricRepository;
use forge_core::tags::FactsRepository;
use forge_core::{ServerId, WorkspaceId};
use serde_json::Value;

/// Cluster network addresses of nodes whose mesh is up.
pub async fn fabric_ips(fabrics: &dyn FabricRepository, ws: WorkspaceId) -> HashMap<String, String> {
    fabric_nodes(fabrics, ws).await.into_iter().filter_map(|(id, n)| Some((id, n.ip?))).collect()
}

/// A node's place in its cluster's fabric, as stack planning needs it.
#[derive(Debug, Clone, Default)]
pub struct FabricNode {
    /// Mesh address, when the node's WireGuard part is in sync.
    pub ip: Option<String>,
    /// Docker name of the cluster container network, when it is `ok` on
    /// the node.
    pub network: Option<String>,
}

/// Every fabric member of a workspace, by server id. Nodes outside any
/// fabric are absent.
pub async fn fabric_nodes(fabrics: &dyn FabricRepository, ws: WorkspaceId) -> HashMap<String, FabricNode> {
    let mut out: HashMap<String, FabricNode> = HashMap::new();

    // Planning reads fabrics best effort: without them every node simply
    // binds to loopback and joins no network, which the preview says.
    let list = fabrics.list_fabrics(Some(ws)).await.unwrap_or_default();

    for f in list {
        let field = |id: &str, k: &str| f.status.pointer(&format!("/nodes/{id}/{k}")).and_then(Value::as_str);
        let iface = interface_name(&f.cluster_id.to_string());

        for l in serde_json::from_value::<Vec<Lease>>(f.leases.clone()).unwrap_or_default() {
            if l.kind != LeaseKind::Node {
                continue;
            }

            let up = field(&l.owner, "state") == Some("ok");
            let network = field(&l.owner, "network") == Some(forge_catalog::fabric::NETWORK_OK);
            let node = FabricNode {
                ip: up.then(|| l.cidr.first().to_string()),
                network: (up && network).then(|| network_name(&iface)),
            };
            out.insert(l.owner, node);
        }
    }

    out
}

/// What a node's facts say about the cluster network.
#[derive(Debug, Clone, Copy, Default)]
pub struct NodeCaps {
    /// The agent reports the `mesh_network` capability fact.
    pub mesh: bool,
    /// The agent reports `forge_dns: running`.
    pub forge_dns_running: bool,
    /// The agent takes the typed container options on app specs
    /// (`design/plans/service-orchestration.md` step 1).
    pub container_options: bool,
}

/// A node's cluster-network capabilities from its facts. Missing or
/// unreadable facts mean an older agent: no capabilities.
pub async fn node_caps(facts: &dyn FactsRepository, server: ServerId) -> NodeCaps {
    match facts.facts_of(server).await {
        Ok(Some((f, _))) => NodeCaps {
            mesh: f.get("mesh_network").and_then(Value::as_bool) == Some(true),
            forge_dns_running: f.get("forge_dns").and_then(Value::as_str) == Some("running"),
            container_options: f.get("container_options").and_then(Value::as_bool) == Some(true),
        },
        Ok(None) => NodeCaps::default(),
        Err(e) => {
            tracing::warn!(error = %e, %server, "reading node facts failed; planning without the cluster network");
            NodeCaps::default()
        }
    }
}

/// Whether a node's agent reports the `mesh_network` capability fact.
pub async fn mesh_capable(facts: &dyn FactsRepository, server: ServerId) -> bool {
    node_caps(facts, server).await.mesh
}

/// Preview notes for the cluster container network (exact texts in
/// D-172).
pub const NOTE_NO_FABRIC: &str = "services are reachable from other nodes only through published ports; create the cluster network to reach them by name";

fn note_not_in_sync(node: &str) -> String {
    format!("{node}: cluster network not applied yet; services will join it on the next deploy after it is in sync")
}

fn note_old_agent(node: &str) -> String {
    format!("{node}: update its agent to put services on the cluster network")
}

/// What [`decide_mesh`] knows about the node and the stack.
#[derive(Debug, Clone, Copy)]
pub struct MeshFlags {
    /// The node's agent can put services on the cluster network.
    pub capable: bool,
    /// The stack turned the cluster network off.
    pub stack_off: bool,
}

/// Decides a node's `mesh_network` and the note that explains a `None`.
pub fn decide_mesh(fabric: Option<&FabricNode>, flags: MeshFlags, node: &str) -> (Option<String>, Option<String>) {
    let MeshFlags { capable, stack_off } = flags;

    if stack_off {
        return (None, None);
    }

    let Some(f) = fabric else { return (None, Some(NOTE_NO_FABRIC.to_owned())) };
    let Some(net) = f.network.clone() else { return (None, Some(note_not_in_sync(node))) };

    if !capable {
        return (None, Some(note_old_agent(node)));
    }

    (Some(net), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mesh_is_decided_from_fabric_fact_and_opt_out() {
        let up = FabricNode { ip: Some("10.64.0.2".into()), network: Some("forge-forgea1b2c3".into()) };
        let synced_without_net = FabricNode { ip: Some("10.64.0.2".into()), network: None };

        assert_eq!(
            decide_mesh(Some(&up), MeshFlags { capable: true, stack_off: false }, "lab-b"),
            (Some("forge-forgea1b2c3".into()), None)
        );
        assert_eq!(decide_mesh(Some(&up), MeshFlags { capable: true, stack_off: true }, "lab-b"), (None, None));
        assert_eq!(
            decide_mesh(None, MeshFlags { capable: true, stack_off: false }, "lab-b"),
            (None, Some(NOTE_NO_FABRIC.to_owned()))
        );
        assert_eq!(
            decide_mesh(Some(&synced_without_net), MeshFlags { capable: true, stack_off: false }, "lab-b").1.unwrap(),
            "lab-b: cluster network not applied yet; services will join it on the next deploy after it is in sync"
        );
        assert_eq!(
            decide_mesh(Some(&up), MeshFlags { capable: false, stack_off: false }, "lab-b"),
            (None, Some("lab-b: update its agent to put services on the cluster network".to_owned()))
        );
    }
}
