//! Applying a profile to its edges, taking it off them, and their live
//! state.

use std::time::Duration;

use forge_catalog::ingress::{ClusterProfile, IngressOp, KeepalivedNode};
use forge_catalog::node_command::NodeCommand;
use forge_core::model::Cluster;
use forge_core::node_jobs::AppliedBy;
use forge_core::{ClusterId, DomainError, ServerId};
use serde_json::{Value, json};

use super::{Actor, Profiles, edge_ids};
use crate::{IngressError, IngressResult};

/// The profile without the edges that report `removed`. Everything else
/// (mode, Nginx, VRRP, DNS) is kept, so adding an edge again restores it; an
/// empty edge list means the cluster has no edge.
#[must_use]
pub fn release_removed(mut profile: ClusterProfile, results: &Value) -> ClusterProfile {
    if let Some(ingress) = profile.ingress.as_mut() {
        ingress.edges.retain(|e| results[&e.server_id]["status"].as_str() != Some("removed"));
    }

    profile
}

/// A stored profile about to be applied or removed.
pub struct Stored {
    pub cluster: Cluster,
    pub profile: ClusterProfile,
    /// Holds the VRRP secret: left out of `Debug`.
    pub status: Value,
}

impl std::fmt::Debug for Stored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stored").field("cluster", &self.cluster.id).finish_non_exhaustive()
    }
}

impl Profiles {
    /// The cluster and its stored profile; `missing` is the 400 without one.
    pub async fn stored(&self, id: ClusterId, missing: &str) -> IngressResult<Stored> {
        let cluster = self.clusters.get_cluster(id).await?;
        let (profile, status) = self.load(id).await?.ok_or_else(|| IngressError::bad_request(missing))?;

        Ok(Stored { cluster, profile, status })
    }

    /// The edges an apply or remove runs on; a 400 when there are none.
    pub fn edges_to_operate(profile: &ClusterProfile) -> IngressResult<Vec<ServerId>> {
        if profile.ingress.is_none() {
            return Err(IngressError::bad_request("this profile has no edge nodes"));
        }

        let ids = edge_ids(profile)?;

        if ids.is_empty() {
            return Err(IngressError::bad_request("this profile has no edge nodes"));
        }

        Ok(ids)
    }

    /// Runs the profile's Nginx (and keepalived) apply, or its removal, on
    /// each of its edges ([`Self::edges_to_operate`], which the caller has
    /// authorized). Answers per edge.
    async fn edges_op(
        &self,
        actor: &Actor,
        profile: &ClusterProfile,
        auth: &str,
        remove: bool,
    ) -> IngressResult<Value> {
        let Some(ingress) = &profile.ingress else {
            return Err(IngressError::bad_request("this profile has no edge nodes"));
        };

        let ids = Self::edges_to_operate(profile)?;
        let mut out = serde_json::Map::new();

        for (index, e) in ids.iter().enumerate() {
            let op = if remove {
                IngressOp::Remove
            } else {
                IngressOp::Apply {
                    nginx: Box::new(ingress.nginx.clone()),
                    keepalived: ingress
                        .uses_vrrp()
                        .then(|| Box::new(KeepalivedNode { spec: ingress.clone(), index, auth: auth.to_owned() })),
                }
            };

            let r = self.run_node(actor, *e, NodeCommand::Ingress { op }, Duration::from_secs(120)).await?;

            let status = match (remove, r["status"].as_str()) {
                (_, Some("failed")) => "failed",
                (false, Some("succeeded")) => "applied",
                (true, Some("succeeded")) => "removed",
                _ => "pending",
            };

            let mut entry = json!({
                "status": status, "error": r["error"], "job_id": r["job_id"], "updated_at": self.clock.now().0,
            });
            let warnings = crate::sites::warnings_of(&r);

            if !warnings.is_empty() {
                entry["warnings"] = json!(warnings);
            }

            out.insert(e.to_string(), entry);
        }

        Ok(Value::Object(out))
    }

    /// Applies the stored profile on its edges (authorized by the caller), publishes its
    /// DNS records and stores the status. The DNS health loop keeps the
    /// records current as `actor`.
    pub async fn apply(&self, actor: &Actor, id: ClusterId, stored: Stored) -> IngressResult<Value> {
        let Stored { profile, mut status, .. } = stored;
        let auth = status["vrrp_auth"].as_str().unwrap_or_default().to_owned();
        let edges = self.edges_op(actor, &profile, &auth, false).await?;
        status["edges"] = edges.clone();
        status["dirty"] = json!(false);
        status["applied_at"] = json!(self.clock.now().0);

        // DNS: publish now; the health loop keeps it current as this caller.
        let mut dns = Value::Null;

        if profile.ingress.as_ref().is_some_and(|i| i.dns.is_some()) {
            let by = AppliedBy { principal: actor.principal.clone(), context: actor.context, at: self.clock.now() };
            status["applied_by"] = serde_json::to_value(&by).map_err(DomainError::internal)?;
            dns = self.publish(id, &profile, &status, &by).await;
            status["dns"] = dns.clone();
        }

        self.save_status(id, &profile, status).await?;

        Ok(json!({ "edges": edges, "dns": dns }))
    }

    /// Takes the stored profile off its edges (authorized by the caller).
    ///
    /// Issue #25: an edge the profile was taken off holds no ingress role
    /// any more, so it can leave the cluster. Edges whose removal failed or
    /// is still pending keep the role, so the operator can retry the removal.
    pub async fn remove(&self, actor: &Actor, id: ClusterId, stored: Stored) -> IngressResult<Value> {
        let Stored { profile, mut status, .. } = stored;
        let edges = self.edges_op(actor, &profile, "", true).await?;
        let profile = release_removed(profile, &edges);
        status["edges"] = edges.clone();
        status["dirty"] = json!(true);
        self.save_status(id, &profile, status).await?;

        Ok(json!({ "edges": edges }))
    }

    /// Live Nginx, keepalived and VIP state of the edges the caller may
    /// manage (read-only commands).
    pub async fn live(&self, actor: &Actor, profile: &ClusterProfile, ids: &[ServerId]) -> IngressResult<Value> {
        let vips: Vec<String> =
            profile.ingress.as_ref().and_then(|i| i.vrrp.as_ref()).map(|v| v.vips.clone()).unwrap_or_default();
        let mut edges = serde_json::Map::new();

        for e in ids {
            let op = IngressOp::Status { vips: vips.clone() };
            let r = self.run_node(actor, *e, NodeCommand::Ingress { op }, Duration::from_secs(15)).await?;
            edges.insert(e.to_string(), json!({ "status": r["status"], "error": r["error"], "state": r["result"] }));
        }

        Ok(json!({ "edges": edges }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(edges: &[&str]) -> ClusterProfile {
        let edges: Vec<Value> = edges.iter().map(|e| json!({ "server_id": e })).collect();
        serde_json::from_value(json!({ "ingress": { "mode": "standalone", "edges": edges } })).unwrap_or_default()
    }

    /// Issue #25: removed edges lose the role; failed or pending ones keep it.
    #[test]
    fn removing_the_profile_releases_only_removed_edges() {
        let results =
            json!({ "a": { "status": "removed" }, "b": { "status": "failed" }, "c": { "status": "pending" } });
        let left = release_removed(profile(&["a", "b", "c"]), &results);
        let ids: Vec<&str> = left.ingress.iter().flat_map(|i| i.edges.iter().map(|e| e.server_id.as_str())).collect();
        assert_eq!(ids, ["b", "c"]);
        let all = json!({ "a": { "status": "removed" } });
        let left = release_removed(profile(&["a"]), &all);
        let ingress = left.ingress.expect("settings are kept");
        assert!(ingress.edges.is_empty(), "no edge left");
        assert_eq!(ingress.mode, profile(&["a"]).ingress.expect("profile").mode);
    }
}
