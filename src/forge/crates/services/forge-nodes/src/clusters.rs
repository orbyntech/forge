//! Clusters: named groups of nodes inside a workspace. Creating, renaming
//! and deleting one; the handlers authorize and audit around these calls.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::model::{Cluster, ClusterMode, Server};
use forge_core::ports::{
    ClusterProfileRepository, ClusterRepository, FabricRepository, ServiceRepository, TenancyRepository,
};
use forge_core::swarm::SwarmRepository;
use forge_core::{Clock, ClusterId, DomainError, EnvironmentId, ServerId, WorkspaceId};
use serde::Deserialize;

use crate::error::{NodesError, NodesResult};

/// Largest accepted badge image (the data URL, base64 included).
const ICON_MAX: usize = 128 * 1024;

// The body of a cluster create or update. No doc comment: the OpenAPI
// document shows the schema as it was when the type lived in the API.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ClusterInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    /// Up to 4 letters or digits; empty derives initials from the name.
    #[serde(default)]
    pub abbr: Option<String>,
    /// Absent keeps the current image, `""` removes it, else a data URL.
    #[serde(default)]
    pub icon: Option<String>,
    /// `default` or `swarm`; set at creation only. Absent means `default` on
    /// create and "unchanged" on update.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub mode: Option<ClusterMode>,
}

/// The cluster use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Clusters {
    pub clusters: Arc<dyn ClusterRepository>,
    pub cluster_profiles: Arc<dyn ClusterProfileRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    /// Swarm membership, which must end before a node changes cluster.
    pub swarm_members: Arc<dyn SwarmRepository>,
    /// Services, counted per cluster for the cluster list.
    pub services: Arc<dyn ServiceRepository>,
    pub clock: Arc<dyn Clock>,
}

impl Clusters {
    /// Creates a cluster in `ws` from `req`.
    pub async fn create(&self, ws: WorkspaceId, req: &ClusterInput) -> NodesResult<Cluster> {
        self.check_environment(ws, req.environment_id).await?;
        let c = Cluster {
            id: ClusterId::new(),
            workspace_id: ws,
            name: valid_cluster_name(&req.name)?,
            description: req.description.chars().take(500).collect(),
            environment_id: req.environment_id,
            abbr: valid_abbr(req.abbr.as_deref().unwrap_or(""))?,
            icon: valid_icon(req.icon.as_deref().unwrap_or(""))?,
            mode: req.mode.unwrap_or_default(),
            region: None,
            created_at: self.clock.now(),
        };
        self.clusters.create_cluster(&c).await?;

        Ok(c)
    }

    /// Renames or re-describes cluster `id`; its mode never changes.
    pub async fn update(&self, id: ClusterId, req: &ClusterInput) -> NodesResult<Cluster> {
        let mut c = self.clusters.get_cluster(id).await?;
        if req.mode.is_some_and(|m| m != c.mode) {
            return Err(NodesError::bad_request("a cluster's mode cannot be changed after it is created"));
        }

        self.check_environment(c.workspace_id, req.environment_id).await?;
        c.name = valid_cluster_name(&req.name)?;
        c.description = req.description.chars().take(500).collect();
        c.environment_id = req.environment_id;

        if let Some(a) = &req.abbr {
            c.abbr = valid_abbr(a)?;
        }

        if let Some(i) = &req.icon {
            c.icon = valid_icon(i)?;
        }

        self.clusters.update_cluster(&c).await?;

        Ok(c)
    }

    /// Sets or clears cluster `id`'s region (free text, up to 64
    /// characters; empty clears it).
    pub async fn set_region(&self, id: ClusterId, region: Option<&str>) -> NodesResult<Cluster> {
        let region = valid_region(region.unwrap_or(""))?;
        self.clusters.set_cluster_region(id, region.as_deref()).await?;
        let c = self.clusters.get_cluster(id).await?;

        Ok(c)
    }

    /// How many environments and services each cluster of `ws` holds.
    /// Clusters without any are left out.
    pub async fn usage(&self, ws: WorkspaceId) -> NodesResult<HashMap<ClusterId, ClusterUsage>> {
        let environments = self.tenancy.list_environments(ws, None).await?;
        let services = self.services.list_services(None).await?;

        Ok(count_usage(&environments, &services))
    }

    /// Deletes cluster `id`, its profile and its fabric, and returns what
    /// was deleted. Refused while environments live in it (D-056).
    ///
    /// Not atomic: the profile and the fabric go first, so a failure leaves
    /// the cluster in place and a retry finishes the delete.
    pub async fn delete(&self, id: ClusterId) -> NodesResult<Cluster> {
        let c = self.clusters.get_cluster(id).await?;
        let environments = self.tenancy.list_environments(c.workspace_id, Some(id)).await?;

        if !environments.is_empty() {
            let names: Vec<&str> = environments.iter().map(|n| n.name.as_str()).collect();

            return Err(DomainError::Conflict(format!(
                "move this cluster's environments to another cluster first: {}",
                names.join(", ")
            ))
            .into());
        }

        self.cluster_profiles.delete_cluster_profile(id).await?;
        self.fabrics.delete_fabric(id).await?;
        self.clusters.delete_cluster(id).await?;

        Ok(c)
    }

    /// Refuses a cluster of another workspace.
    pub async fn check_cluster(&self, workspace: WorkspaceId, cluster: ClusterId) -> NodesResult<()> {
        check_in_workspace(self.clusters.as_ref(), workspace, cluster).await
    }

    /// Moves node `server` into `cluster` and `environment` (either may be
    /// none). Refused while the node still has roles in the cluster it
    /// leaves.
    pub async fn assign(
        &self,
        server: &Server,
        cluster: Option<ClusterId>,
        environment: Option<EnvironmentId>,
    ) -> NodesResult<()> {
        if let Some(old) = server.cluster_id.filter(|old| Some(*old) != cluster) {
            self.handover_blockers(server.id, old).await?;
        }

        self.clusters.assign_server(server.id, cluster, environment).await?;

        Ok(())
    }

    /// Roles a node has in its cluster that must move before the node does.
    async fn handover_blockers(&self, node: ServerId, cluster: ClusterId) -> NodesResult<()> {
        let mut roles = Vec::new();

        if let Some(m) = self.swarm_members.get_member(node).await?
            && m.cluster_id == cluster
        {
            // Failed members too: the node may still be in the swarm until a
            // forced leave has removed it.
            roles.push("Docker Swarm member (Cluster → Swarm → Leave)");
        }

        if let Some(p) = self.cluster_profiles.get_cluster_profile(cluster).await?
            && is_edge(&p.profile, node)
        {
            roles.push("ingress edge (Cluster → Ingress)");
        }

        if roles.is_empty() {
            return Ok(());
        }

        Err(DomainError::Conflict(format!(
            "the node is still the cluster's {}; move that role to another node first",
            roles.join(" and ")
        ))
        .into())
    }

    /// Refuses an environment of another workspace.
    pub async fn check_environment(&self, workspace: WorkspaceId, env: Option<EnvironmentId>) -> NodesResult<()> {
        if let Some(e) = env
            && self.tenancy.get_environment(e).await?.workspace_id != workspace
        {
            return Err(NodesError::bad_request("environment belongs to another workspace"));
        }

        Ok(())
    }
}

/// Refuses a cluster of another workspace (a 400, as the API always
/// answered).
pub async fn check_in_workspace(
    clusters: &dyn ClusterRepository,
    workspace: WorkspaceId,
    cluster: ClusterId,
) -> NodesResult<()> {
    if clusters.get_cluster(cluster).await?.workspace_id != workspace {
        return Err(NodesError::bad_request("cluster belongs to another workspace"));
    }

    Ok(())
}

/// Whether `node` is listed in the profile's ingress edges. An empty edge
/// list (after **Remove profile**) means no edge (#25).
fn is_edge(profile: &serde_json::Value, node: ServerId) -> bool {
    let id = node.to_string();
    profile["ingress"]["edges"]
        .as_array()
        .is_some_and(|edges| edges.iter().any(|e| e["server_id"].as_str() == Some(id.as_str())))
}

/// What a cluster holds, for the cluster list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClusterUsage {
    pub environments: usize,
    pub services: usize,
}

/// Counts environments per cluster, and services through their
/// environment's cluster. Environments without a cluster count nowhere.
fn count_usage(
    environments: &[forge_core::model::Environment],
    services: &[forge_core::model::Service],
) -> HashMap<ClusterId, ClusterUsage> {
    let mut by_env = HashMap::new();
    let mut out: HashMap<ClusterId, ClusterUsage> = HashMap::new();

    for e in environments {
        if let Some(c) = e.cluster_id {
            by_env.insert(e.id, c);
            out.entry(c).or_default().environments += 1;
        }
    }

    for s in services {
        if let Some(c) = by_env.get(&s.environment_id) {
            out.entry(*c).or_default().services += 1;
        }
    }

    out
}

/// A region: trimmed, up to 64 printable characters; empty is none.
fn valid_region(s: &str) -> NodesResult<Option<String>> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }

    if s.chars().count() > 64 || s.chars().any(char::is_control) {
        return Err(NodesError::bad_request("region: up to 64 characters, no control characters"));
    }

    Ok(Some(s.to_owned()))
}

fn valid_cluster_name(name: &str) -> NodesResult<String> {
    let n = name.trim();
    let ok = !n.is_empty()
        && n.len() <= 63
        && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '));

    if ok { Ok(n.to_owned()) } else { Err(NodesError::bad_request("cluster name: 1-63 letters, digits, space, - _ .")) }
}

fn valid_abbr(s: &str) -> NodesResult<String> {
    let s = s.trim().to_uppercase();
    if s.chars().count() > 4 || !s.chars().all(|c| c.is_alphanumeric()) {
        return Err(NodesError::bad_request("abbreviation: up to 4 letters or digits"));
    }

    Ok(s)
}

/// Accept only base64 data URLs of common image types. SVG is allowed: the UI
/// renders badges with `<img>`, where scripts in an SVG never run.
fn valid_icon(s: &str) -> NodesResult<Option<String>> {
    if s.is_empty() {
        return Ok(None);
    }

    if s.len() > ICON_MAX {
        return Err(NodesError::bad_request("image is larger than 128 KB"));
    }

    let ok =
        ["png", "jpeg", "webp", "gif", "svg+xml"].iter().any(|t| s.starts_with(&format!("data:image/{t};base64,")));
    let body = s.split_once(',').map(|(_, b)| b).unwrap_or("");
    if !ok || !body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {
        return Err(NodesError::bad_request("image must be a PNG, JPEG, WebP, GIF or SVG data URL"));
    }

    Ok(Some(s.to_owned()))
}

#[cfg(test)]
mod tests;
