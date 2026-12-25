//! Applying a site on its edges, and re-applying the sites that route to a
//! service after a rollout.

use std::time::Duration;

use forge_catalog::SiteSpec;
use forge_catalog::node_command::{NodeCommand, SiteCommand};
use forge_core::model::Site;
use forge_core::node_jobs::{AppliedBy, EndpointFlow};
use forge_core::{DomainError, DomainResult, ServerId, ServiceId};
use serde_json::{Value, json};

use super::{Sites, spec_of};
use crate::IngressResult;
use crate::profiles::Actor;

/// How long one edge has to apply or remove a site.
const EDGE_WAIT: Duration = Duration::from_secs(150);

/// Most warnings kept for one edge, and the longest one kept.
const MAX_WARNINGS: usize = 20;
const MAX_WARNING_CHARS: usize = 1000;

/// What an edge's entry in `edge_status` keeps of the answer `r`: the status,
/// the error, and the warnings the node gave with a successful apply.
fn edge_entry(status: &str, r: &Value, now: i64) -> Value {
    let mut entry = json!({ "status": status, "error": r["error"], "job_id": r["job_id"], "updated_at": now });
    let warnings: Vec<String> = r["result"]["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(MAX_WARNINGS)
        .map(|w| w.chars().take(MAX_WARNING_CHARS).collect())
        .collect();

    if !warnings.is_empty() {
        entry["warnings"] = json!(warnings);
    }

    entry
}

/// Who applied `site` last; `None` for one that was never applied (or whose
/// record cannot be read: nobody to act as).
pub(super) fn applied_by(site: &Site) -> Option<AppliedBy> {
    site.edge_status.get("_applied_by").cloned().and_then(|v| serde_json::from_value(v).ok())
}

impl Sites {
    /// Runs `action` for `site` on each of `edges` as `actor`, records each
    /// edge's status on the site and saves it. The caller has authorized
    /// every edge.
    pub async fn on_edges(
        &self,
        actor: &Actor,
        site: &mut Site,
        action: SiteCommand,
        (spec, edges): (SiteSpec, Vec<ServerId>),
    ) -> IngressResult<Vec<Value>> {
        let attach = action == SiteCommand::Apply && spec.tls == forge_catalog::sites::Tls::Uploaded;
        let site_id = site.id.clone();
        let mut results = Vec::new();

        for (e, spec) in self.per_edge(&spec, &edges).await? {
            let command = NodeCommand::Site { action, spec: Box::new(spec) }.to_value()?;
            let flow = EndpointFlow { site: site_id.clone(), attach_certificate: attach };
            let r = self.run_node(actor, e, command, EDGE_WAIT, Some(flow)).await?;

            let status = match (action, r["status"].as_str()) {
                (_, Some("failed")) => "failed",
                (SiteCommand::Apply, Some("succeeded")) => "applied",
                (SiteCommand::Remove, Some("succeeded")) => "removed",
                _ => "pending",
            };

            site.edge_status[e.to_string()] = edge_entry(status, &r, self.clock.now().0);
            results.push(json!({ "server_id": e, "result": r }));
        }

        site.updated_at = self.clock.now();
        self.sites.put_site(site).await?;

        Ok(results)
    }

    /// Re-applies every endpoint that routes to `app` (#73), so the edges
    /// follow a rollout: new copies in, drained copies out, canary weights.
    /// Each runs as whoever applied the endpoint last (as certificate
    /// renewals do), and each edge tests the configuration before it
    /// reloads. An endpoint never applied is left alone. Returns the names
    /// of the endpoints applied.
    pub async fn reapply_for_app(&self, app: ServiceId) -> DomainResult<Vec<String>> {
        let message = self.profiles.error_message;
        let sites = self.sites.list_sites().await?;
        let mut done = Vec::new();

        for mut site in sites.into_iter().filter(|s| forge_catalog::ingress::site_targets(&s.config, app)) {
            let Some(by) = applied_by(&site) else { continue };

            let name = site.name.clone();
            let named = |e| DomainError::Invalid(format!("endpoint {name}: {}", message(e)));
            self.refresh_upstreams(&mut site).await.map_err(named)?;
            let spec = spec_of(&site).map_err(named)?;
            let edges = self.current_edges(&site).await.map_err(|e| DomainError::Invalid(message(e)))?;

            // The edges may have changed since the endpoint was saved.
            self.endpoints.check_static_roots(&edges, &spec).await?;
            let attach = spec.tls == forge_catalog::sites::Tls::Uploaded;
            let actor = Actor { principal: by.principal.clone(), context: by.context };
            let site_id = site.id.clone();
            let mut failed = Vec::new();

            for (e, spec) in self.per_edge(&spec, &edges).await.map_err(|e| DomainError::Invalid(message(e)))? {
                let command = NodeCommand::Site { action: SiteCommand::Apply, spec: Box::new(spec) }
                    .to_value()
                    .map_err(|e| DomainError::Invalid(message(e.into())))?;
                let flow = EndpointFlow { site: site_id.clone(), attach_certificate: attach };
                let r = self
                    .run_node(&actor, e, command, EDGE_WAIT, Some(flow))
                    .await
                    .map_err(|e| DomainError::Invalid(message(e)))?;

                let status = match r["status"].as_str() {
                    Some("succeeded") => "applied",
                    Some("failed") => "failed",
                    _ => "pending",
                };

                if status != "applied" {
                    failed.push(format!("{e}: {}", r["error"].as_str().unwrap_or(status)));
                }

                site.edge_status[e.to_string()] = edge_entry(status, &r, self.clock.now().0);
            }

            site.updated_at = self.clock.now();
            self.sites.put_site(&site).await?;

            if !failed.is_empty() {
                return Err(DomainError::Conflict(format!(
                    "endpoint {} did not apply on every edge: {}",
                    site.name,
                    failed.join("; ")
                )));
            }

            done.push(site.name.clone());
        }

        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_keeps_the_nodes_warnings() {
        let r = json!({ "job_id": "j", "status": "succeeded", "result": { "state": "applied", "warnings": ["a", 1, "b"] } });
        let e = edge_entry("applied", &r, 5);
        assert_eq!(e["warnings"], json!(["a", "b"]));
        assert_eq!((e["status"].as_str(), e["updated_at"].as_i64()), (Some("applied"), Some(5)));

        // Older agents send none, and a failed apply has no result.
        let failed = edge_entry("failed", &json!({ "job_id": "j", "status": "failed", "error": "nginx -t" }), 5);
        assert!(failed.get("warnings").is_none());
        assert_eq!(failed["error"], "nginx -t");
    }
}
