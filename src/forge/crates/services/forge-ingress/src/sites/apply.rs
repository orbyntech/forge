//! Applying a site on its edges, and re-applying the sites that route to a
//! service after a rollout.

use std::time::Duration;

use forge_catalog::SiteSpec;
use forge_catalog::node_command::{NodeCommand, SiteCommand};
use forge_core::ingress::EdgeCertificate;
use forge_core::model::Site;
use forge_core::node_jobs::{AppliedBy, EndpointFlow};
use forge_core::tags::SITE_OPTIONS_FACT;
use forge_core::{DomainError, DomainResult, ServerId, ServiceId, Timestamp};
use serde_json::{Value, json};

use super::{Sites, spec_of};
use crate::profiles::Actor;
use crate::{IngressError, IngressResult};

/// How long one edge has to apply or remove a site.
const EDGE_WAIT: Duration = Duration::from_secs(150);

/// Most warnings kept for one edge, and the longest one kept.
const MAX_WARNINGS: usize = 20;
const MAX_WARNING_CHARS: usize = 1000;

/// The warnings a node gave with a successful answer `r`.
pub(crate) fn warnings_of(r: &Value) -> Vec<String> {
    r["result"]["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .take(MAX_WARNINGS)
        .map(|w| w.chars().take(MAX_WARNING_CHARS).collect())
        .collect()
}

/// What an edge's entry in `edge_status` keeps of the answer `r`: the status,
/// the error, and the warnings the node gave with a successful apply. The
/// certificate is what the node read now, else what was known `before`.
fn edge_entry(status: &str, r: &Value, before: Option<EdgeCertificate>, now: Timestamp) -> Value {
    let mut entry = json!({ "status": status, "error": r["error"], "job_id": r["job_id"], "updated_at": now });
    let warnings = warnings_of(r);

    if !warnings.is_empty() {
        entry["warnings"] = json!(warnings);
    }

    let cert = match EdgeCertificate::in_answer(r) {
        Some(read) => Some(EdgeCertificate::read_again(before.as_ref(), read, now).settled()),
        None => before,
    };

    if let Some(cert) = cert.filter(|_| status != "removed") {
        entry["cert"] = json!(cert);
    }

    entry
}

/// Who applied `site` last; `None` for one that was never applied (or whose
/// record cannot be read: nobody to act as).
pub(super) fn applied_by(site: &Site) -> Option<AppliedBy> {
    site.edge_status.get("_applied_by").cloned().and_then(|v| serde_json::from_value(v).ok())
}

impl Sites {
    /// Refuses a site with an option the agent of one of its `edges` does
    /// not read yet: that agent would refuse the whole site, with a message
    /// about an unknown field.
    async fn check_agents(&self, spec: &SiteSpec, edges: &[ServerId]) -> IngressResult<()> {
        if !spec.uses_new_options() {
            return Ok(());
        }

        let facts = self.routing.addresses.facts.all_facts().await?;
        let old = edges.iter().find(|e| facts.get(e).is_none_or(|(f, _)| f[SITE_OPTIONS_FACT] != true));
        let Some(old) = old else { return Ok(()) };
        let node = self.servers.get_server(*old).await?;

        Err(IngressError::bad_request(format!(
            "endpoint {} uses options that need agent 0.1.13 or newer: update the agent on {} first",
            spec.name,
            node.display_name.unwrap_or(node.hostname)
        )))
    }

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

        if action == SiteCommand::Apply {
            self.check_agents(&spec, &edges).await?;
        }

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

            let key = e.to_string();
            site.edge_status[&key] = edge_entry(status, &r, EdgeCertificate::of(site, &key), self.clock.now());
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
            self.check_agents(&spec, &edges).await.map_err(named)?;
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

                let key = e.to_string();
                site.edge_status[&key] = edge_entry(status, &r, EdgeCertificate::of(&site, &key), self.clock.now());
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
        let e = edge_entry("applied", &r, None, Timestamp(5));
        assert_eq!(e["warnings"], json!(["a", "b"]));
        assert_eq!((e["status"].as_str(), e["updated_at"].as_i64()), (Some("applied"), Some(5)));

        // Older agents send none, and a failed apply has no result.
        let failed = edge_entry(
            "failed",
            &json!({ "job_id": "j", "status": "failed", "error": "nginx -t" }),
            None,
            Timestamp(5),
        );
        assert!(failed.get("warnings").is_none());
        assert_eq!(failed["error"], "nginx -t");
    }

    /// Every apply used to forget the certificate until the next check.
    #[test]
    fn an_apply_keeps_and_updates_what_is_known_of_the_certificate() {
        let before = EdgeCertificate { days_left: Some(40), renew_error: Some("refused".into()), ..Default::default() };
        let failed = json!({ "status": "failed", "error": "nginx -t" });
        let kept = edge_entry("failed", &failed, Some(before.clone()), Timestamp(5));
        assert_eq!(
            (kept["cert"]["days_left"].as_i64(), kept["cert"]["renew_error"].as_str()),
            (Some(40), Some("refused"))
        );

        let read = json!({ "result": { "certificate": { "days_left": 89, "not_after": 7, "domains": ["a.example.com"], "uncovered": [] } } });
        let now = edge_entry("applied", &read, Some(before.clone()), Timestamp(5));
        assert_eq!(
            now["cert"],
            json!({ "days_left": 89, "not_after": 7, "domains": ["a.example.com"], "checked_at": 5 })
        );

        let none = json!({ "result": { "certificate": null } });
        assert!(edge_entry("applied", &none, None, Timestamp(5)).get("cert").is_none());
        assert!(edge_entry("removed", &none, Some(before), Timestamp(5)).get("cert").is_none());
    }
}
