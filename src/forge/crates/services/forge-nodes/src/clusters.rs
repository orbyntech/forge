//! Clusters: named groups of nodes inside a workspace. Creating, renaming
//! and deleting one; the handlers authorize and audit around these calls.

use std::sync::Arc;

use forge_core::model::{Cluster, ClusterMode};
use forge_core::ports::{ClusterProfileRepository, ClusterRepository, FabricRepository, TenancyRepository};
use forge_core::{Clock, ClusterId, DomainError, EnvironmentId, WorkspaceId};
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
