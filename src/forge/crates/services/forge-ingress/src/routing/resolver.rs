//! [`Resolver`] turns typed targets into Nginx upstreams (`ip:port`). A Forge
//! service expands to every node it is placed on. A node (app or node
//! target) is reached at its fabric (mesh) address only when its mesh is up
//! and every edge of the endpoint is up in the same fabric; otherwise at the
//! node's own (LAN) address ([`pick_address`]). Active placements become
//! active upstreams, standby placements standby upstreams. A service rolled
//! out by a deployment (#73) expands to the copies that take traffic on each
//! node (slot `a`/`b` on their own ports), with their weights; a copy at
//! weight 0 is left out (drained).

use std::collections::HashMap;

use forge_catalog::SiteSpec;
use forge_catalog::fabric::{FabricSpec, Lease, LeaseKind};
use forge_catalog::ingress::Target;
use forge_core::ClusterId;
use forge_core::ServiceId;
use serde_json::Value;

use super::Routing;
use crate::{IngressError, IngressResult};

/// One resolved hop to a backend.
#[derive(Debug, Clone)]
pub struct Upstream {
    pub address: String,
    pub standby: bool,
    /// Node the address belongs to, when known.
    pub server_id: Option<String>,
    /// Last state the node reported for the placement (`active`, `failed`, …).
    pub state: Option<String>,
    /// Relative weight (100 unless a rollout shifts traffic between copies).
    pub weight: u32,
    /// Its node reports the copy unhealthy, so it is left out while another
    /// copy serves (D-330).
    pub held: bool,
}

/// Upstreams for Nginx: active and standby addresses, and the weights of
/// active ones that are not 100 (while a rollout shifts traffic, #73).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    pub active: Vec<String>,
    pub standby: Vec<String>,
    pub weights: std::collections::BTreeMap<String, u32>,
}

impl Resolved {
    /// Splits hops into the lists Nginx gets. When nothing is active, the
    /// standby copies take over as active ones and keep their weights.
    fn of(hops: Vec<Upstream>) -> Self {
        let mut r = Self::default();

        for u in hops {
            let dst = if u.standby { &mut r.standby } else { &mut r.active };

            if u.weight != 100 {
                r.weights.insert(u.address.clone(), u.weight);
            }

            if !dst.contains(&u.address) {
                dst.push(u.address);
            }
        }

        // A standby that is also active is just active.
        r.standby.retain(|a| !r.active.contains(a));

        if r.active.is_empty() {
            r.active = std::mem::take(&mut r.standby);
        }

        r.weights.retain(|a, _| r.active.contains(a));

        r
    }
}

/// `hops` without the held copies. When only held copies are left, they stay:
/// an unhealthy copy may still answer, an empty list never does.
fn without_held(hops: Vec<Upstream>) -> Vec<Upstream> {
    if hops.iter().all(|h| h.held) {
        return hops;
    }

    hops.into_iter().filter(|h| !h.held).collect()
}

/// Address book for one resolution pass.
#[derive(Debug, Clone)]
pub struct Resolver {
    /// Node id → its own (LAN / primary) address.
    lan: HashMap<String, String>,
    /// Node id → (cluster, fabric address), only for nodes whose mesh is up.
    mesh: HashMap<String, (ClusterId, String)>,
    /// The edges that will connect to the upstreams, when known: the mesh
    /// address is used only when every edge is up in the target's fabric.
    edges: Option<Vec<String>>,
    /// Fabric domain per cluster, for display names.
    pub(super) domains: HashMap<ClusterId, String>,
}

pub(crate) fn host_port(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

/// The address an edge set uses to reach a node (issue #18, the same rule as
/// the fleet's names, D-084): the node's fabric address only when the node's
/// mesh is up (`mesh`) and every edge is up in that same fabric
/// (`edge_fabrics`: each edge's cluster when its mesh is up, else `None`);
/// otherwise the node's own address. With no edges known, the fabric address
/// is used when the node has one.
#[must_use]
pub fn pick_address<'a>(
    lan: &'a str,
    mesh: Option<(ClusterId, &'a str)>,
    edge_fabrics: Option<&[Option<ClusterId>]>,
) -> &'a str {
    match (mesh, edge_fabrics) {
        (Some((_, m)), None) => m,
        (Some((c, m)), Some(edges)) if !edges.is_empty() && edges.iter().all(|e| *e == Some(c)) => m,
        _ => lan,
    }
}

impl Resolver {
    /// Node addresses: the fabric address of nodes whose mesh is up in their
    /// cluster's network, and every node's own address. Which one a target
    /// gets depends on the edges ([`Self::for_edges`]).
    pub async fn new(routing: &Routing) -> IngressResult<Self> {
        let mut mesh: HashMap<String, (ClusterId, String)> = HashMap::new();
        let mut domains = HashMap::new();

        for f in routing.fabrics.list_fabrics(None).await? {
            if let Ok(spec) = serde_json::from_value::<FabricSpec>(f.spec.clone()) {
                domains.insert(f.cluster_id, spec.domain);
            }

            // Only nodes whose mesh is up: an address on a node where the
            // network failed to apply would be unreachable.
            let up = |id: &str| f.status.pointer(&format!("/nodes/{id}/state")).and_then(Value::as_str) == Some("ok");

            for l in serde_json::from_value::<Vec<Lease>>(f.leases.clone()).unwrap_or_default() {
                if l.kind == LeaseKind::Node && up(&l.owner) {
                    let ip = l.cidr.first().to_string();
                    mesh.insert(l.owner, (f.cluster_id, ip));
                }
            }
        }

        let mut lan = HashMap::new();

        for s in routing.servers.list_servers(None).await? {
            lan.insert(s.id.to_string(), routing.addresses.of(&s).await);
        }

        Ok(Self { lan, mesh, edges: None, domains })
    }

    /// Resolves targets for these edges: a target's fabric address only when
    /// every edge is in the same fabric, else its own address.
    #[must_use]
    pub fn for_edges<I: IntoIterator<Item = S>, S: ToString>(mut self, edges: I) -> Self {
        self.edges = Some(edges.into_iter().map(|e| e.to_string()).collect());
        self
    }

    /// The address the edges use for node `id`.
    fn addr(&self, id: &str) -> Option<String> {
        let lan = self.lan.get(id)?;
        let mesh = self.mesh.get(id).map(|(c, m)| (*c, m.as_str()));
        let edges: Option<Vec<Option<ClusterId>>> =
            self.edges.as_ref().map(|es| es.iter().map(|e| self.mesh.get(e).map(|(c, _)| *c)).collect());

        Some(pick_address(lan, mesh, edges.as_deref()).to_owned())
    }

    /// Expands one target. `standby` marks every resulting upstream standby
    /// (a target listed under standby targets).
    pub async fn expand(&self, routing: &Routing, t: &Target, standby: bool) -> IngressResult<Vec<Upstream>> {
        match t {
            Target::App { service_id, port } => {
                if *port == 0 {
                    return Err(IngressError::bad_request("port must be 1–65535"));
                }

                let id: ServiceId = service_id.parse().map_err(|_| IngressError::bad_request("invalid service id"))?;
                let slots = routing.deployments.list_slots(id).await?;
                let mut out = Vec::new();

                // A Swarm service without slots: the routing mesh answers on
                // every node of the swarm (D-171).
                if slots.is_empty()
                    && let Some(app) = routing.services.get_service(id).await?
                    && let Some(cluster) = forge_core::swarm::swarm_of_environment(
                        routing.tenancy.as_ref(),
                        routing.clusters.as_ref(),
                        app.environment_id,
                    )
                    .await?
                {
                    return self.swarm_upstreams(routing, cluster, *port, standby).await;
                }

                let held = routing.traffic.service_traffic(id).await?.held;

                for i in routing.services.list_instances(id).await? {
                    let sid = i.server_id.to_string();
                    let Some(host) = self.addr(&sid) else { continue };
                    let held = held.iter().any(|h| h.server_id == i.server_id);
                    let copies: Vec<&forge_core::deploy::SlotRecord> =
                        slots.iter().filter(|s| s.server_id == i.server_id).collect();

                    if copies.is_empty() {
                        out.push(Upstream {
                            address: host_port(&host, *port),
                            standby: standby || i.role == forge_core::model::InstanceRole::Standby,
                            server_id: Some(sid),
                            state: i.state.clone(),
                            weight: 100,
                            held,
                        });
                        continue;
                    }

                    for c in copies.into_iter().filter(|c| c.weight > 0) {
                        // The unslotted copy listens on the service port itself.
                        let p = if c.slot.is_empty() {
                            Some(*port)
                        } else {
                            forge_core::deploy::port_map(c).get(port).copied()
                        };

                        let Some(p) = p else { continue };
                        out.push(Upstream {
                            address: host_port(&host, p),
                            standby: standby || i.role == forge_core::model::InstanceRole::Standby,
                            server_id: Some(sid.clone()),
                            state: i.state.clone(),
                            weight: c.weight,
                            held,
                        });
                    }
                }

                Ok(out)
            }
            Target::Swarm { cluster_id, port, .. } => {
                let cluster: ClusterId =
                    cluster_id.parse().map_err(|_| IngressError::bad_request("invalid cluster id"))?;
                self.swarm_upstreams(routing, cluster, *port, standby).await
            }
            other => {
                let a = other.resolve(|id| self.addr(id)).map_err(IngressError::bad_request)?;

                let server_id = match other {
                    Target::Node { server_id, .. } => Some(server_id.clone()),
                    _ => None,
                };

                Ok(vec![Upstream { address: a, standby, server_id, state: None, weight: 100, held: false }])
            }
        }
    }

    /// Every joined node of the cluster's swarm at `port`: the routing mesh
    /// answers there whichever node runs the tasks.
    async fn swarm_upstreams(
        &self,
        routing: &Routing,
        cluster: ClusterId,
        port: u16,
        standby: bool,
    ) -> IngressResult<Vec<Upstream>> {
        if port == 0 {
            return Err(IngressError::bad_request("port must be 1–65535"));
        }

        let members = routing.swarms.list_members(cluster).await?;
        let mut out = Vec::new();

        for m in members.into_iter().filter(|m| m.state == forge_core::swarm::MemberState::Joined) {
            let sid = m.server_id.to_string();
            let Some(host) = self.addr(&sid) else { continue };
            out.push(Upstream {
                address: host_port(&host, port),
                standby,
                server_id: Some(sid),
                state: None,
                weight: 100,
                held: false,
            });
        }

        Ok(out)
    }

    /// Fills in the upstreams, standbys and weights of `spec`: the default
    /// rule's from `targets` and `standby`, each path rule's from its own
    /// typed targets. A rule without typed targets keeps what it has.
    pub async fn resolve_spec(
        &self,
        routing: &Routing,
        spec: &mut SiteSpec,
        targets: &[Target],
        standby: &[Target],
    ) -> IngressResult<()> {
        if !targets.is_empty() || !standby.is_empty() {
            let r = self.resolve(routing, targets, standby).await?;
            (spec.upstreams, spec.standby, spec.weights) = (r.active, r.standby, r.weights);
        }

        for rule in &mut spec.rules {
            if !rule.targets.is_empty() || !rule.standby_targets.is_empty() {
                let r = self.resolve(routing, &rule.targets, &rule.standby_targets).await?;
                (rule.upstreams, rule.standby, rule.weights) = (r.active, r.standby, r.weights);
            }
        }

        Ok(())
    }

    /// Upstream lists for Nginx, with the weights of active copies.
    pub async fn resolve(&self, routing: &Routing, targets: &[Target], standby: &[Target]) -> IngressResult<Resolved> {
        let mut hops = Vec::new();

        for (list, is_standby) in [(targets, false), (standby, true)] {
            for t in list {
                let ups = self.expand(routing, t, is_standby).await?;
                if ups.is_empty()
                    && let Target::App { service_id, .. } = t
                {
                    return Err(IngressError::bad_request(format!(
                        "service {service_id} is not placed on any node yet; deploy it first"
                    )));
                }

                if ups.is_empty()
                    && let Target::Swarm { .. } = t
                {
                    return Err(IngressError::bad_request("the swarm has no joined node yet"));
                }

                hops.extend(ups);
            }
        }

        Ok(Resolved::of(without_held(hops)))
    }

    /// The address the edges (when set) use for a node.
    #[must_use]
    pub fn address_of(&self, server_id: &str) -> Option<String> {
        self.addr(server_id)
    }

    /// Every address a node may be reached at: its own and its fabric address.
    #[must_use]
    pub fn addresses_of(&self, server_id: &str) -> Vec<String> {
        self.lan.get(server_id).into_iter().chain(self.mesh.get(server_id).map(|(_, m)| m)).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hop(address: &str, standby: bool, weight: u32) -> Upstream {
        Upstream { address: address.into(), standby, server_id: None, state: None, weight, held: false }
    }

    #[test]
    fn weights_follow_the_copies_that_take_traffic() {
        let r = Resolved::of(vec![hop("a:1", false, 90), hop("a:2", false, 10), hop("b:1", false, 100)]);
        assert_eq!((r.active.len(), r.standby.len()), (3, 0));
        assert_eq!(r.weights, [("a:1".to_owned(), 90), ("a:2".to_owned(), 10)].into());

        // Only standby copies: they take over with their weights.
        let r = Resolved::of(vec![hop("a:1", true, 90), hop("a:2", true, 10)]);
        assert_eq!((r.active.len(), r.standby.len()), (2, 0));
        assert_eq!(r.weights, [("a:1".to_owned(), 90), ("a:2".to_owned(), 10)].into());

        // Behind active ones, only active upstreams have weights.
        let r = Resolved::of(vec![hop("b:1", false, 100), hop("a:1", true, 90), hop("b:1", true, 100)]);
        assert_eq!((r.active, r.standby), (vec!["b:1".to_owned()], vec!["a:1".to_owned()]));
        assert!(r.weights.is_empty());
    }

    #[test]
    fn held_copies_are_left_out_while_another_copy_serves() {
        let held = |address| Upstream { held: true, ..hop(address, false, 100) };
        let left = |hops| Resolved::of(without_held(hops)).active;

        assert_eq!(left(vec![hop("a:1", false, 100), held("b:1")]), ["a:1"]);
        assert_eq!(left(vec![hop("a:1", true, 100), held("b:1")]), ["a:1"], "a standby takes over");
        assert_eq!(left(vec![held("a:1"), held("b:1")]), ["a:1", "b:1"], "never empty");
    }

    /// Issue #18: an edge outside the targets' fabric gets their LAN address.
    #[test]
    fn mesh_addresses_only_when_every_edge_shares_the_fabric() {
        let (control, lab) = (ClusterId::new(), ClusterId::new());
        let mesh = Some((lab, "10.64.0.16"));
        let lan = "192.168.1.20";

        // Edge in another cluster (or with no mesh up): LAN.
        assert_eq!(pick_address(lan, mesh, Some(&[Some(control)])), lan);
        assert_eq!(pick_address(lan, mesh, Some(&[None])), lan);

        // Edge in the same fabric: mesh.
        assert_eq!(pick_address(lan, mesh, Some(&[Some(lab)])), "10.64.0.16");

        // One edge outside is enough to need the LAN address (one upstream
        // list serves every edge).
        assert_eq!(pick_address(lan, mesh, Some(&[Some(lab), Some(control)])), lan);

        // Target without a mesh up: LAN, whatever the edges.
        assert_eq!(pick_address(lan, None, Some(&[Some(lab)])), lan);

        // Edges unknown (display only): the mesh address when there is one.
        assert_eq!(pick_address(lan, mesh, None), "10.64.0.16");
        assert_eq!(pick_address(lan, mesh, Some(&[])), lan);
    }
}
