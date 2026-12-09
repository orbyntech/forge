//! The rows of the fleet's names and the list one node writes.

use super::*;

/// One name in the fleet: what it is, where it points and its ports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameRow {
    pub name: String,
    /// `node`, `service`, `stack-service` (every healthy replica of a
    /// compose service) or `replica` (one compose container).
    pub kind: &'static str,
    pub server_id: ServerId,
    /// The node's label (for a service, the node running it).
    pub node: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_id: Option<ClusterId>,
    /// The address other nodes outside its fabric use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<IpAddr>,
    /// The address nodes in the same fabric use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh_address: Option<Ipv4Addr>,
    /// Service: `<environment>/<app>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// Service: ports published on the node.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<PublishedPort>,
    /// Stack service: the port its SRV record names (forge-dns only, never
    /// the hosts file).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub srv: Option<SrvPort>,
}

/// Row kinds.
pub const KIND_NODE: &str = "node";
pub const KIND_SERVICE: &str = "service";
pub const KIND_STACK_SERVICE: &str = "stack-service";
pub const KIND_REPLICA: &str = "replica";

/// One compose container as the stack node state records it.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct StateRow {
    #[serde(default)]
    pub service: String,
    #[serde(default)]
    pub number: Option<u32>,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub health: Option<String>,
    #[serde(default)]
    pub mesh_ip: Option<Ipv4Addr>,
}

/// A deployed stack, as names need it.
#[derive(Debug, Clone)]
pub struct StackNames {
    pub workspace_id: WorkspaceId,
    pub environment_id: forge_core::EnvironmentId,
    pub stack: String,
    /// Compose services with a container port: the first one and its protocol.
    pub ports: HashMap<String, (u16, String)>,
    /// Container rows of every node part.
    pub rows: Vec<(ServerId, StateRow)>,
}

/// Where one stack's names live besides the stack itself.
#[derive(Debug)]
pub struct StackLabels<'a> {
    pub environment: &'a str,
    pub cluster: Option<ClusterId>,
}

/// Builds a full name from labels and a cluster (`None` when invalid).
pub type NameBuilder<'a> = dyn Fn(&[&str], Option<ClusterId>) -> Option<String> + 'a;

/// The `stack-service` and `replica` rows of one stack (D-175). Only running containers on the cluster network have an address,
/// and only services with a container port get a name. `name` builds a
/// full name from labels and the cluster.
pub fn stack_rows(
    st: &StackNames,
    labels: &StackLabels<'_>,
    node_label: &dyn Fn(ServerId) -> String,
    name: &NameBuilder<'_>,
) -> Vec<NameRow> {
    let mut out = Vec::new();
    let Some(stack) = label_from(&st.stack) else { return out };

    for (server, r) in &st.rows {
        let (Some(ip), Some((port, proto))) = (r.mesh_ip, st.ports.get(&r.service)) else { continue };
        let Some(svc) = label_from(&r.service) else { continue };

        if r.state != "running" {
            continue;
        }

        let row = |name: String, kind: &'static str, srv: Option<SrvPort>| NameRow {
            name,
            kind,
            server_id: *server,
            node: node_label(*server),
            cluster_id: labels.cluster,
            address: None,
            mesh_address: Some(ip),
            app: Some(format!("{}/{}", labels.environment, st.stack)),
            ports: Vec::new(),
            srv,
        };
        let healthy = r.health.as_deref().is_none_or(|h| h.is_empty() || h == "healthy");

        if healthy && let Some(n) = name(&[&svc, &stack, labels.environment], labels.cluster) {
            let srv = SrvPort { service: svc.clone(), port: *port, proto: proto.clone() };
            out.push(row(n, KIND_STACK_SERVICE, Some(srv)));
        }

        let replica = r.number.map(|n| format!("{svc}-{n}"));

        if let Some(n) = replica.and_then(|rep| name(&[&rep, &stack, labels.environment], labels.cluster)) {
            out.push(row(n, KIND_REPLICA, None));
        }
    }

    out
}

/// Everything the lists are built from, for one workspace.
#[derive(Debug, Default)]
pub struct Fleet {
    pub suffix: String,
    pub servers: Vec<Server>,
    pub labels: HashMap<ServerId, NodeLabel>,
    pub rows: Vec<NameRow>,
    /// Cluster labels, for each cluster's zone (`<cluster>.<suffix>`).
    pub clusters: HashMap<ClusterId, String>,
    /// Fabric subnets: their addresses get PTR records.
    pub subnets: HashMap<ClusterId, Cidr>,
}

impl Fleet {
    /// The list one node writes: every row with the address it should use.
    #[must_use]
    pub fn entries_for(&self, target: &Server) -> Vec<NameEntry> {
        let mut out: Vec<NameEntry> = self
            .rows
            .iter()
            .filter_map(|r| {
                let same_fabric = r.cluster_id.is_some() && r.cluster_id == target.cluster_id;
                let ip = match (same_fabric, r.mesh_address, r.address) {
                    (true, Some(m), _) => IpAddr::V4(m),
                    (_, _, Some(a)) if !a.is_loopback() || r.server_id == target.id => a,
                    _ => return None,
                };

                Some(NameEntry { name: r.name.clone(), ip })
            })
            .filter(|e| e.validate().is_ok())
            .collect();
        out.sort();
        out.dedup();
        out.truncate(forge_catalog::names::MAX_ENTRIES);

        out
    }
}

/// A service name that equals a node name: the node keeps it. A replica
/// name that equals a service or stack-service name: the service keeps it.
pub fn resolve_clashes(rows: &mut Vec<NameRow>) {
    let nodes: HashSet<String> = rows.iter().filter(|r| r.kind == KIND_NODE).map(|r| r.name.clone()).collect();
    rows.retain(|r| r.kind == KIND_NODE || !nodes.contains(&r.name));

    let services: HashSet<String> = rows
        .iter()
        .filter(|r| r.kind == KIND_SERVICE || r.kind == KIND_STACK_SERVICE)
        .map(|r| r.name.clone())
        .collect();
    rows.retain(|r| r.kind != KIND_REPLICA || !services.contains(&r.name));
}

/// Each applied fabric's subnet.
pub(super) fn fabric_subnets(fabrics: &[forge_core::model::FabricRecord]) -> HashMap<ClusterId, Cidr> {
    fabrics
        .iter()
        .filter_map(|f| {
            let spec: forge_catalog::fabric::FabricSpec = serde_json::from_value(f.spec.clone()).ok()?;

            Some((f.cluster_id, spec.subnet))
        })
        .collect()
}

/// A node's full name in its workspace, for the API.
#[must_use]
pub fn node_name(fleet: &Fleet, id: ServerId) -> Option<&NameRow> {
    fleet.rows.iter().find(|r| r.kind == "node" && r.server_id == id)
}
