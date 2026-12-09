//! Cluster ingress profiles: the Nginx layout (standalone, active-standby,
//! active-active) on the cluster's edge nodes, and the DNS records that
//! point at them ([`dns`]).
//!
//! Node operations are `agent.command` jobs run as the caller; the job
//! runner authorizes every step. The handlers authorize each edge before
//! calling in (`proxy.manage`, and `server.command` for a custom block).

mod dns;
mod edges;

use std::sync::Arc;

use forge_catalog::ingress::ClusterProfile;
use forge_catalog::node_command::NodeCommand;
use forge_core::model::{Cluster, ClusterProfileRecord, NodeRole, Server};
use forge_core::node_jobs::{NodeJob, NodeJobError, NodeJobs};
use forge_core::ports::{AuditRecorder, ClusterProfileRepository, ClusterRepository, ServerRepository, SiteRepository};
use forge_core::{AuthzContext, Clock, ClusterId, DomainError, Principal, ServerId};
use serde_json::{Value, json};

pub use dns::{health_of, zone_for};
pub use edges::release_removed;

use crate::node_addresses::NodeAddresses;
use crate::{IngressError, IngressResult};

/// Who a node operation runs as.
#[derive(Debug, Clone)]
pub struct Actor {
    pub principal: Principal,
    pub context: AuthzContext,
}

/// The ingress profile use cases.
#[derive(Debug, Clone)]
pub struct Profiles {
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub profiles: Arc<dyn ClusterProfileRepository>,
    pub sites: Arc<dyn SiteRepository>,
    pub node_jobs: Arc<dyn NodeJobs>,
    pub addresses: NodeAddresses,
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    /// The message the API gives for an error: stored in the DNS status,
    /// which the API has always filled with that message.
    pub error_message: fn(IngressError) -> String,
}

impl From<NodeJobError> for IngressError {
    fn from(e: NodeJobError) -> Self {
        match e {
            NodeJobError::BadCommand(m) => Self::BadRequest(m),
            NodeJobError::Domain(e) => Self::Domain(e),
        }
    }
}

/// The edge ids of a profile (none without ingress).
pub fn edge_ids(p: &ClusterProfile) -> IngressResult<Vec<ServerId>> {
    p.ingress
        .as_ref()
        .map(|i| {
            i.edges
                .iter()
                .map(|e| e.server_id.parse().map_err(|_| IngressError::bad_request("invalid edge id")))
                .collect()
        })
        .unwrap_or_else(|| Ok(Vec::new()))
}

/// The edges that must allow `server.command`: every edge when the profile
/// has a non-empty global custom block, which runs as root inside nginx.
pub fn custom_edges(profile: &ClusterProfile) -> IngressResult<Vec<ServerId>> {
    let custom = profile.ingress.as_ref().is_some_and(|i| !i.nginx.custom.trim().is_empty());

    if custom { edge_ids(profile) } else { Ok(Vec::new()) }
}

impl Profiles {
    /// Runs `command` on `server` as `actor` and waits up to `wait`.
    pub(crate) async fn run_node(
        &self,
        actor: &Actor,
        server: ServerId,
        command: NodeCommand,
        wait: std::time::Duration,
    ) -> IngressResult<Value> {
        let job = NodeJob {
            principal: actor.principal.clone(),
            context: actor.context,
            server,
            command: command.to_value()?,
            wait,
            endpoint: None,
        };
        let outcome = self.node_jobs.run(job).await?;

        Ok(outcome.to_value())
    }

    /// Cluster members plus the control node (which takes part in every
    /// cluster).
    pub async fn members(&self, cluster: ClusterId) -> IngressResult<Vec<Server>> {
        Ok(self
            .servers
            .list_servers(None)
            .await?
            .into_iter()
            .filter(|s| s.cluster_id == Some(cluster) || s.role == NodeRole::Control)
            .collect())
    }

    /// The stored profile and its status, if any.
    pub async fn load(&self, cluster: ClusterId) -> IngressResult<Option<(ClusterProfile, Value)>> {
        let Some(rec) = self.profiles.get_cluster_profile(cluster).await? else { return Ok(None) };
        let p = serde_json::from_value(rec.profile)
            .map_err(|e| IngressError::bad_request(format!("stored cluster profile is invalid: {e}")))?;

        Ok(Some((p, rec.status)))
    }

    /// Stores the profile with a new status.
    pub async fn save_status(&self, id: ClusterId, profile: &ClusterProfile, status: Value) -> IngressResult<()> {
        self.profiles
            .put_cluster_profile(&ClusterProfileRecord {
                cluster_id: id,
                profile: serde_json::to_value(profile).map_err(DomainError::internal)?,
                status,
                updated_at: self.clock.now(),
            })
            .await?;

        Ok(())
    }

    /// The profile page: the cluster, its profile and status (without the
    /// VRRP secret and the applier) and its members with their addresses.
    pub async fn view(&self, id: ClusterId) -> IngressResult<Value> {
        let cluster = self.clusters.get_cluster(id).await?;
        let mut out_members = Vec::new();

        for s in self.members(id).await? {
            out_members.push(json!({
                "id": s.id,
                "name": s.display_name.clone().unwrap_or_else(|| s.hostname.clone()),
                "hostname": s.hostname,
                "role": s.role,
                "status": s.status,
                "os": s.os,
                "address": self.addresses.of(&s).await,
            }));
        }

        let (profile, status) = match self.load(id).await? {
            Some((p, mut st)) => {
                if let Some(o) = st.as_object_mut() {
                    o.remove("vrrp_auth");
                    o.remove("applied_by");
                }

                (Some(p), st)
            }
            None => (None, json!({})),
        };

        Ok(json!({ "cluster": cluster, "profile": profile, "status": status, "members": out_members }))
    }

    /// Checks a profile before saving: valid, and every edge a member of the
    /// cluster. Returns the cluster.
    pub async fn check(&self, id: ClusterId, profile: &ClusterProfile) -> IngressResult<Cluster> {
        let cluster = self.clusters.get_cluster(id).await?;
        profile.validate().map_err(IngressError::bad_request)?;
        let ids: Vec<ServerId> = self.members(id).await?.iter().map(|s| s.id).collect();

        if let Some(bad) = edge_ids(profile)?.into_iter().find(|e| !ids.contains(e)) {
            return Err(IngressError::bad_request(format!("node {bad} is not a member of this cluster")));
        }

        Ok(cluster)
    }

    /// Saves a checked profile, marked dirty; the VRRP secret is made once.
    pub async fn save(&self, id: ClusterId, profile: &ClusterProfile) -> IngressResult<()> {
        let mut status = self.profiles.get_cluster_profile(id).await?.map_or_else(|| json!({}), |r| r.status);

        if status.get("vrrp_auth").and_then(Value::as_str).is_none() {
            status["vrrp_auth"] = json!(forge_secrets::crypto::random_token::<6>());
        }

        status["dirty"] = json!(true);

        self.save_status(id, profile, status).await
    }
}
