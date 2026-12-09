//! Keeps Let's Encrypt certificates on the edges valid without anyone acting.
//!
//! Every 6 hours (and a minute after start) each Let's Encrypt endpoint is
//! checked on each of its edges (`certbot certificates`). A certificate with
//! [`RENEW_AT_DAYS`] days or fewer left, or missing, is renewed on that edge
//! (`certbot --force-renewal`, `nginx -t`, reload). Certbot's own timer
//! normally renews at 30 days; this is the backstop that guarantees it.
//! Failed renewals are retried on the next pass, then every hour once inside
//! the window. Results are kept per edge in `edge_status[edge].cert` and every
//! renewal is audited (`site.certificate.renew`).
//!
//! Commands run as the principal who last applied the endpoint, re-authorized
//! by the job runner on every step.

use std::sync::Arc;
use std::time::Duration;

use forge_catalog::node_command::{NodeCommand, SiteCommand};
use forge_catalog::sites::Tls;
use forge_core::model::{AuditEvent, AuditOutcome, Site};
use forge_core::node_jobs::AppliedBy;
use forge_core::{EntityKind, EntityRef, ServerId};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{Sites, spec_of};
use crate::IngressResult;
use crate::profiles::Actor;

/// Renew when this many days or fewer are left.
pub const RENEW_AT_DAYS: i64 = 5;
const PASS: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(3600);
const WAIT: Duration = Duration::from_secs(240);

/// Whether a certificate in this state must be renewed now.
#[must_use]
pub fn due(cert: &Value) -> bool {
    if cert.get("missing").is_some() {
        return true;
    }

    cert.get("days_left").and_then(Value::as_i64).is_some_and(|d| d <= RENEW_AT_DAYS)
}

impl Sites {
    /// Runs one site command for `spec` on `edge` as `actor`.
    async fn site_command(
        &self,
        actor: &Actor,
        edge: ServerId,
        action: SiteCommand,
        spec: forge_catalog::SiteSpec,
    ) -> IngressResult<Value> {
        let command = NodeCommand::Site { action, spec: Box::new(spec) }.to_value()?;

        self.run_node(actor, edge, command, WAIT, None).await
    }

    /// Checks (and if due, or `force`, renews) one endpoint on every edge.
    /// Returns whether any renewal failed. The caller has authorized
    /// `actor` on the edges, or `actor` is who last applied the endpoint.
    pub async fn check_certificates(&self, site: &mut Site, actor: &Actor, force: bool) -> bool {
        let Ok(spec) = spec_of(site) else { return false };
        if spec.tls != Tls::Acme {
            return false;
        }

        let Ok(edges) = self.current_edges(site).await else { return false };
        let Ok(per) = self.per_edge(&spec, &edges).await else { return false };
        let message = self.profiles.error_message;
        let mut failed = false;

        for (edge, spec) in per {
            let now = self.clock.now().0;
            let key = edge.to_string();
            let mut cert = json!({ "checked_at": now });

            if !force {
                let r = self.site_command(actor, edge, SiteCommand::Status, spec.clone()).await;

                match r {
                    Ok(r) if r["status"] == "succeeded" => {
                        if let Some(c) = r["result"]["certificate"].as_object() {
                            for (k, v) in c {
                                cert[k] = v.clone();
                            }
                        }
                    }
                    Ok(r) => cert["error"] = r["error"].clone(),
                    Err(e) => cert["error"] = json!(message(e)),
                }
            }

            if force || due(&cert) {
                let before = cert.get("days_left").cloned();
                let r = self.site_command(actor, edge, SiteCommand::Renew, spec).await;

                let (ok, err) = match r {
                    Ok(r) if r["status"] == "succeeded" => {
                        if let Some(c) = r["result"]["certificate"].as_object() {
                            for (k, v) in c {
                                cert[k] = v.clone();
                            }
                        }

                        (true, None)
                    }
                    Ok(r) => (false, r["error"].as_str().map(str::to_owned).or(Some("renewal did not finish".into()))),
                    Err(e) => (false, Some(message(e))),
                };

                if let Some(o) = cert.as_object_mut() {
                    o.remove("missing");
                }

                if ok {
                    cert["renewed_at"] = json!(now);
                    cert["renew_error"] = Value::Null;
                } else {
                    failed = true;
                    cert["renew_error"] = json!(err);
                }

                let ev = AuditEvent::new(
                    actor.principal.to_string(),
                    forge_core::audit_actions::SITE_CERTIFICATE_RENEW,
                    EntityRef::new(EntityKind::Server, edge),
                    if ok { AuditOutcome::Success } else { AuditOutcome::Failure },
                )
                .in_org(Some(site.workspace_id))
                .with_details(json!({ "site": site.name, "days_left_before": before, "forced": force, "error": err, "automatic": !force }));

                if let Err(e) = self.audit.record(ev).await {
                    tracing::error!(error = %e, "audit write failed");
                }
            }

            if !site.edge_status.is_object() {
                site.edge_status = json!({});
            }

            if !site.edge_status[&key].is_object() {
                site.edge_status[&key] = json!({});
            }

            site.edge_status[&key]["cert"] = cert;
        }

        if let Err(e) = self.sites.put_site(site).await {
            tracing::warn!(error = %e, "saving certificate status failed");
        }

        failed
    }

    /// One pass over every Let's Encrypt endpoint. Returns whether something
    /// is still due (a failed renewal), so the loop comes back sooner.
    async fn renewal_pass(&self) -> bool {
        let Ok(sites) = self.sites.list_sites().await else { return true };
        let mut retry = false;

        for mut site in sites {
            if site.config["spec"]["tls"] != "acme" {
                continue;
            }

            let Some(by) =
                site.edge_status.get("_applied_by").cloned().and_then(|v| serde_json::from_value::<AppliedBy>(v).ok())
            else {
                continue; // never applied
            };

            let actor = Actor { principal: by.principal, context: by.context };
            retry |= self.check_certificates(&mut site, &actor, false).await;
        }

        retry
    }

    /// The renewal loop, until `shutdown` changes.
    pub async fn run_renewals(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let mut wait = Duration::from_secs(60);

        loop {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => break,
            }
            wait = if self.renewal_pass().await { RETRY } else { PASS };
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::due;

    #[test]
    fn renews_at_five_days_or_when_missing() {
        assert!(!due(&json!({ "days_left": 30 })));
        assert!(!due(&json!({ "days_left": 6 })));
        assert!(due(&json!({ "days_left": 5 })));
        assert!(due(&json!({ "days_left": -1 })));
        assert!(due(&json!({ "missing": true })));
        assert!(!due(&json!({ "error": "agent offline" })), "unknown state: check again, do not hammer");
    }
}
