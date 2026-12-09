//! A cluster's fabric plan: its subnet, address leases and pins, saved,
//! applied, retried and removed (D-172). The API handlers authorize each
//! call and hand over the members they checked.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use forge_catalog::fabric::{Cidr, DEFAULT_POOL, FabricOp, FabricSpec, Lease, allocate, suggest_subnet};
use forge_catalog::node_command::NodeCommand;
use forge_core::model::{AgentStatus, Cluster, FabricRecord, Server};
use forge_core::node_jobs::{AppliedBy, NodeJob, NodeJobOutcome, NodeJobs};
use forge_core::ports::{
    ClusterRepository, FabricRepository, ServerRepository, ServiceRepository, SettingsRepository, TenancyRepository,
};
use forge_core::{AuthzContext, Clock, ClusterId, DomainError, Principal, ServerId, WorkspaceId};
use forge_ingress::node_addresses::NodeAddresses;
use serde::Deserialize;
use serde_json::{Value, json};

use super::reconcile::reset;
use crate::names::NameSuffix;
use crate::{NodesError, NodesResult};

/// Settings key of the address pool clusters are carved from.
pub const POOL_SETTING: &str = "fabric.pool";

/// How long removing the mesh from one member may take.
const REMOVE_WAIT: Duration = Duration::from_secs(60);

fn bad(e: impl std::fmt::Display) -> NodesError {
    NodesError::bad_request(e.to_string())
}

/// `PUT /clusters/{id}/fabric`: the plan and its pinned leases.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FabricInput {
    #[schemars(with = "serde_json::Value")]
    pub spec: FabricSpec,
    #[serde(default)]
    #[schemars(with = "Vec<serde_json::Value>")]
    pub pins: Vec<Lease>,
}

/// A service with an address in the cluster: id, name and environment name.
#[derive(Debug, Clone)]
pub struct ServiceOwner {
    pub id: String,
    pub name: String,
    pub environment: String,
}

/// What `GET /clusters/{id}/fabric` shows.
#[derive(Debug)]
pub struct FabricView {
    pub record: Option<FabricRecord>,
    /// Each member and the address it is reached at.
    pub members: Vec<(Server, String)>,
    pub services: Vec<ServiceOwner>,
}

/// A free subnet for a cluster and what it had to avoid.
#[derive(Debug)]
pub struct Suggestion {
    pub subnet: Cidr,
    pub pool: Cidr,
    pub domain: String,
    /// Subnets in use and who uses them.
    pub taken: Vec<(Cidr, String)>,
}

/// A saved plan.
#[derive(Debug)]
pub struct Saved {
    /// The leases after allocation (`None` if the plan was gone meanwhile).
    pub leases: Option<Value>,
    /// The subnet changed: every old lease was dropped.
    pub moved: bool,
    /// The record before the save.
    pub previous: Option<FabricRecord>,
}

/// The fabric use cases.
#[derive(Debug, Clone)]
pub struct Fabrics {
    pub fabrics: Arc<dyn FabricRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub services: Arc<dyn ServiceRepository>,
    /// The address pool setting.
    pub settings: Arc<dyn SettingsRepository>,
    pub addresses: NodeAddresses,
    /// The names suffix a suggested domain ends in.
    pub suffix: NameSuffix,
    /// Runs the mesh removal on members.
    pub jobs: Arc<dyn NodeJobs>,
    pub clock: Arc<dyn Clock>,
}

impl Fabrics {
    /// A cluster.
    pub async fn cluster(&self, id: ClusterId) -> NodesResult<Cluster> {
        Ok(self.clusters.get_cluster(id).await?)
    }

    /// The nodes in a cluster.
    pub async fn members(&self, cluster: ClusterId) -> NodesResult<Vec<Server>> {
        Ok(self.servers.list_servers(None).await?.into_iter().filter(|s| s.cluster_id == Some(cluster)).collect())
    }

    async fn pool(&self) -> NodesResult<Cidr> {
        let v = self.settings.all_settings().await?.into_iter().find(|(k, _)| k == POOL_SETTING).map(|(_, v)| v);

        v.as_deref().unwrap_or(DEFAULT_POOL).parse().map_err(bad)
    }

    /// Node and service ids that get addresses in this cluster.
    async fn owners(&self, cluster: ClusterId) -> NodesResult<(Vec<Server>, Vec<ServiceOwner>)> {
        let nodes = self.members(cluster).await?;
        let c = self.clusters.get_cluster(cluster).await?;
        let mut services = Vec::new();

        for ns in self.tenancy.list_environments(c.workspace_id, Some(cluster)).await? {
            for a in self.services.list_services(Some(ns.id)).await? {
                services.push(ServiceOwner {
                    id: a.id.to_string(),
                    name: a.name.clone(),
                    environment: ns.name.clone(),
                });
            }
        }

        Ok((nodes, services))
    }

    /// Subnets that a new cluster subnet must not overlap: other clusters'
    /// subnets, and the networks nodes already sit on (the /24 of each node
    /// address that is an IPv4 literal).
    async fn taken(&self, ws: WorkspaceId, except: Option<ClusterId>) -> NodesResult<Vec<(Cidr, String)>> {
        let mut out = Vec::new();

        for f in self.fabrics.list_fabrics(Some(ws)).await? {
            if Some(f.cluster_id) == except {
                continue;
            }

            // A spec that does not parse claims no subnet; a cluster that is
            // gone shows with an empty name.
            if let Ok(s) = serde_json::from_value::<FabricSpec>(f.spec) {
                let name = self.clusters.get_cluster(f.cluster_id).await.map(|c| c.name).unwrap_or_default();
                out.push((s.subnet, format!("cluster {name}")));
            }
        }

        for s in self.servers.list_servers(Some(ws)).await? {
            if let Ok(ip) = self.addresses.of(&s).await.parse::<Ipv4Addr>()
                && let Ok(c) = Cidr::new(ip, 24)
            {
                out.push((c, format!("network of {}", s.display_name.clone().unwrap_or_else(|| s.hostname.clone()))));
            }
        }

        Ok(out)
    }

    /// Recompute and store the leases of a cluster's fabric (no-op without
    /// one). Called after spec / pin changes and when cluster membership
    /// changes; existing addresses are kept.
    pub async fn reallocate(&self, cluster: ClusterId) -> NodesResult<Option<FabricRecord>> {
        let Some(mut rec) = self.fabrics.get_fabric(cluster).await? else { return Ok(None) };
        let spec: FabricSpec = serde_json::from_value(rec.spec.clone()).map_err(bad)?;

        // Unreadable pins or leases count as none: the plan is rebuilt.
        let pins: Vec<Lease> = serde_json::from_value(rec.pins.clone()).unwrap_or_default();
        let previous: Vec<Lease> = serde_json::from_value(rec.leases.clone()).unwrap_or_default();
        let (nodes, services) = self.owners(cluster).await?;
        let node_ids: Vec<String> = nodes.iter().map(|n| n.id.to_string()).collect();
        let svc_ids: Vec<String> = services.iter().map(|s| s.id.clone()).collect();
        let leases = allocate(&spec, &node_ids, &svc_ids, &previous, &pins).map_err(bad)?;
        rec.leases = serde_json::to_value(&leases).map_err(bad)?;
        rec.updated_at = self.clock.now();
        self.fabrics.put_fabric(&rec).await?;

        Ok(Some(rec))
    }

    /// The plan, its members with their addresses, and its services.
    pub async fn view(&self, cluster: ClusterId) -> NodesResult<FabricView> {
        let record = self.fabrics.get_fabric(cluster).await?;
        let (nodes, services) = self.owners(cluster).await?;
        let mut members = Vec::with_capacity(nodes.len());

        for n in nodes {
            let address = self.addresses.of(&n).await;
            members.push((n, address));
        }

        Ok(FabricView { record, members, services })
    }

    /// The next free subnet of `/prefix` in the pool for a cluster of
    /// workspace `ws` (`except`: the cluster itself), and its default domain.
    pub async fn suggest(
        &self,
        ws: WorkspaceId,
        except: Option<ClusterId>,
        name: &str,
        prefix: u8,
    ) -> NodesResult<Suggestion> {
        if !(16..=24).contains(&prefix) {
            return Err(NodesError::bad_request("prefix must be between 16 and 24"));
        }

        let pool = self.pool().await?;
        let taken = self.taken(ws, except).await?;
        let nets: Vec<Cidr> = taken.iter().map(|t| t.0).collect();
        let subnet = suggest_subnet(pool, prefix, &nets)
            .ok_or_else(|| DomainError::Conflict(format!("no free /{prefix} left in the pool {pool}")))?;

        // `<cluster>.<suffix>`: the same names the fleet's hosts block uses (D-084).
        let slug = forge_catalog::names::label_from(name).unwrap_or_else(|| "cluster".into());
        let domain = format!("{slug}.{}", self.suffix.get().await?);

        Ok(Suggestion { subnet, pool, domain, taken })
    }

    /// Validates and saves a cluster's plan, then allocates its leases. A
    /// plan that does not fit puts the previous record back (compensating
    /// write), so the stored plan is always one that allocated.
    pub async fn save(&self, cluster: &Cluster, req: &FabricInput) -> NodesResult<Saved> {
        let id = cluster.id;
        req.spec.validate().map_err(bad)?;

        if let Some((t, why)) =
            self.taken(cluster.workspace_id, Some(id)).await?.into_iter().find(|(t, _)| t.overlaps(&req.spec.subnet))
        {
            return Err(DomainError::Conflict(format!("{} overlaps {t} ({why})", req.spec.subnet)).into());
        }

        let previous = self.fabrics.get_fabric(id).await?;

        // An old spec that does not parse counts as unmoved.
        let moved = previous
            .as_ref()
            .and_then(|p| serde_json::from_value::<FabricSpec>(p.spec.clone()).ok())
            .is_some_and(|old| old.subnet != req.spec.subnet);
        let rec = FabricRecord {
            cluster_id: id,
            spec: serde_json::to_value(&req.spec).map_err(bad)?,
            pins: serde_json::to_value(&req.pins).map_err(bad)?,
            // A new subnet invalidates every old lease.
            leases: if moved { json!([]) } else { previous.as_ref().map(|p| p.leases.clone()).unwrap_or(json!([])) },
            status: previous.as_ref().map(|p| p.status.clone()).unwrap_or(json!({})),
            updated_at: self.clock.now(),
        };
        self.fabrics.put_fabric(&rec).await?;

        let saved = match self.reallocate(id).await {
            Ok(r) => r,
            Err(e) => {
                // Keep the previous state when the new plan does not fit.
                match &previous {
                    Some(p) => self.fabrics.put_fabric(p).await?,
                    None => self.fabrics.delete_fabric(id).await?,
                }

                return Err(e);
            }
        };

        Ok(Saved { leases: saved.map(|r| r.leases), moved, previous })
    }

    /// Nodes whose container network moves with a saved plan's subnet:
    /// their stacks must be redeployed (the helper refuses while containers
    /// are attached).
    pub async fn redeploy_nodes(&self, saved: &Saved) -> NodesResult<Vec<String>> {
        if !saved.moved {
            return Ok(Vec::new());
        }

        match saved.previous.as_ref() {
            Some(rec) => Ok(network_node_names(&*self.servers, &rec.status).await?),
            None => Ok(Vec::new()),
        }
    }

    /// Marks the plan applied by `by` and every member due now. A network
    /// saved in the retired routed mode becomes a mesh.
    pub async fn apply(&self, cluster: ClusterId, by: &AppliedBy) -> NodesResult<()> {
        let mut rec = self.planned(cluster).await?;

        if !rec.status.is_object() {
            rec.status = json!({});
        }

        rec.status["applied_by"] = serde_json::to_value(by).map_err(bad)?;

        // A network saved in the retired routed mode becomes a mesh when applied.
        if rec.spec.get("mode").and_then(Value::as_str) == Some("routed") {
            rec.spec["mode"] = json!("mesh");
        }

        reset(&mut rec, None);
        self.fabrics.put_fabric(&rec).await?;

        Ok(())
    }

    /// Marks one member due now.
    pub async fn resync(&self, cluster: ClusterId, node: ServerId) -> NodesResult<()> {
        let mut rec = self.planned(cluster).await?;
        reset(&mut rec, Some(&node.to_string()));
        self.fabrics.put_fabric(&rec).await?;

        Ok(())
    }

    async fn planned(&self, cluster: ClusterId) -> NodesResult<FabricRecord> {
        self.fabrics
            .get_fabric(cluster)
            .await?
            .ok_or_else(|| DomainError::NotFound("this cluster has no network yet".into()).into())
    }

    /// Whether the plan was ever applied (members may carry the mesh).
    pub async fn applied(&self, cluster: ClusterId) -> NodesResult<bool> {
        Ok(self.fabrics.get_fabric(cluster).await?.is_some_and(|r| r.status.get("applied_by").is_some()))
    }

    /// Removes the plan. `members` (checked by the caller) first lose the
    /// mesh, as `principal`; returns the names of those that were offline or
    /// failed (best effort: they keep a dead interface until removed by hand).
    pub async fn remove(
        &self,
        cluster: ClusterId,
        actor: (&Principal, AuthzContext),
        members: &[Server],
    ) -> NodesResult<Vec<String>> {
        let iface = forge_catalog::fabric::interface_name(&cluster.to_string());
        let mut left = Vec::new();

        for m in members {
            let ok = m.status == AgentStatus::Online && self.remove_mesh(actor, m.id, &iface).await;

            if !ok {
                left.push(m.display_name.clone().unwrap_or(m.hostname.clone()));
            }
        }

        self.fabrics.delete_fabric(cluster).await?;

        Ok(left)
    }

    /// Takes the mesh off one node; whether it succeeded.
    async fn remove_mesh(
        &self,
        (principal, context): (&Principal, AuthzContext),
        server: ServerId,
        iface: &str,
    ) -> bool {
        let op = NodeCommand::Fabric { op: FabricOp::Remove { iface: iface.to_owned() } };

        // A command that does not serialise counts as not cleaned.
        let Ok(command) = op.to_value() else { return false };
        let job = NodeJob { principal: principal.clone(), context, server, command, wait: REMOVE_WAIT, endpoint: None };

        matches!(self.jobs.run(job).await, Ok(NodeJobOutcome::Succeeded { .. }))
    }
}

/// Names of the nodes whose cluster container network is `ok` in a
/// fabric's status.
pub async fn network_node_names(
    servers: &dyn ServerRepository,
    status: &Value,
) -> forge_core::DomainResult<Vec<String>> {
    let up: Vec<String> = status
        .get("nodes")
        .and_then(Value::as_object)
        .map(|nodes| {
            nodes
                .iter()
                .filter(|(_, ns)| ns.get("network").and_then(Value::as_str) == Some(forge_catalog::fabric::NETWORK_OK))
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default();

    if up.is_empty() {
        return Ok(Vec::new());
    }

    Ok(servers
        .list_servers(None)
        .await?
        .into_iter()
        .filter(|s| up.contains(&s.id.to_string()))
        .map(|s| s.display_name.unwrap_or(s.hostname))
        .collect())
}
