//! A site's spec and edges, and keeping its upstreams current.

use forge_catalog::SiteSpec;
use forge_catalog::ingress::Target;
use forge_core::ServerId;
use forge_core::model::Site;
use serde_json::json;

use super::Sites;
use crate::routing::Resolver;
use crate::{IngressError, IngressResult};

/// The stored spec of `site`, named after it.
pub fn spec_of(site: &Site) -> IngressResult<SiteSpec> {
    let mut v = site.config["spec"].clone();
    v["name"] = json!(site.name);

    serde_json::from_value(v).map_err(|e| IngressError::bad_request(format!("stored site is invalid: {e}")))
}

/// The edges stored with `site`.
#[must_use]
pub fn edges_of(site: &Site) -> Vec<ServerId> {
    serde_json::from_value(site.config["edges"].clone()).unwrap_or_default()
}

impl Sites {
    /// Current edges: the cluster profile's when the site belongs to a cluster.
    pub async fn current_edges(&self, site: &Site) -> IngressResult<Vec<ServerId>> {
        let Some(c) = site.config["cluster_id"].as_str().and_then(|c| c.parse().ok()) else {
            return Ok(edges_of(site));
        };

        let Some((profile, _)) = self.profiles.load(c).await? else { return Ok(edges_of(site)) };

        Ok(profile
            .ingress
            .map(|i| i.edges.iter().filter_map(|e| e.server_id.parse().ok()).collect())
            .unwrap_or_default())
    }

    /// The spec each edge gets. With Let's Encrypt on several edges, each
    /// issues its own certificate and asks the others for challenges it
    /// does not hold.
    pub async fn per_edge(&self, spec: &SiteSpec, edges: &[ServerId]) -> IngressResult<Vec<(ServerId, SiteSpec)>> {
        let peers_of = if spec.tls == forge_catalog::sites::Tls::Acme && edges.len() > 1 {
            let r = Resolver::new(&self.routing).await?.for_edges(edges);
            edges.iter().map(|e| (*e, r.address_of(&e.to_string()))).collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let mut out = Vec::with_capacity(edges.len());

        for e in edges {
            let mut s = spec.clone();
            s.acme_peers = peers_of.iter().filter(|(id, _)| id != e).filter_map(|(_, a)| a.clone()).collect();
            s.access_log = self.profile_access_log(*e).await;
            out.push((*e, s));
        }

        Ok(out)
    }

    /// The main access log format of the ingress profile that manages edge
    /// `e` (its cluster's, when `e` is one of that profile's edges); empty
    /// (= `combined`) otherwise. Sites write their logs in their own
    /// `server` blocks, which replaces the profile's `http {}`-level
    /// `access_log`.
    pub async fn profile_access_log(&self, e: ServerId) -> String {
        let Ok(server) = self.servers.get_server(e).await else { return String::new() };
        let Some(c) = server.cluster_id else { return String::new() };
        let Ok(Some((profile, _))) = self.profiles.load(c).await else { return String::new() };
        let id = e.to_string();

        profile
            .ingress
            .filter(|i| i.edges.iter().any(|x| x.server_id == id))
            .map(|i| i.nginx.access_log)
            .filter(|a| a != "combined")
            .unwrap_or_default()
    }

    /// Re-resolves typed targets so the upstreams follow where services run
    /// now (placements move after a deploy or a failover), for the default
    /// rule and every path rule.
    pub async fn refresh_upstreams(&self, site: &mut Site) -> IngressResult<()> {
        // Rows written by Forge always hold valid target lists; a missing list is empty.
        let targets: Vec<Target> = serde_json::from_value(site.config["targets"].clone()).unwrap_or_default();
        let standby: Vec<Target> = serde_json::from_value(site.config["standby_targets"].clone()).unwrap_or_default();
        let mut spec = spec_of(site)?;
        let typed_rules = spec.rules.iter().any(|r| !r.targets.is_empty() || !r.standby_targets.is_empty());
        if targets.is_empty() && standby.is_empty() && !typed_rules {
            return Ok(());
        }

        let edges: Vec<String> = serde_json::from_value(site.config["edges"].clone()).unwrap_or_default();
        let r = Resolver::new(&self.routing).await?.for_edges(edges);

        if !targets.is_empty() || !standby.is_empty() {
            let resolved = r.resolve(&self.routing, &targets, &standby).await?;
            spec.upstreams = resolved.active;
            spec.standby = resolved.standby;

            // Weights only while a rollout shifts traffic (#73).
            spec.weights = resolved.weights;
        }

        for rule in &mut spec.rules {
            if !rule.targets.is_empty() || !rule.standby_targets.is_empty() {
                let (active, standby) = r.upstreams(&self.routing, &rule.targets, &rule.standby_targets).await?;
                rule.upstreams = active;
                rule.standby = standby;
            }
        }

        spec.validate().map_err(IngressError::bad_request)?;
        site.config["spec"] = serde_json::to_value(&spec).map_err(forge_core::DomainError::internal)?;

        Ok(())
    }
}
