//! Keeps Let's Encrypt certificates on the edges valid without anyone acting.
//!
//! Every 6 hours (and a minute after start) each Let's Encrypt endpoint is
//! checked on each of its edges. A certificate with five days or fewer left
//! ([`RENEW_AT_DAYS`](forge_core::ingress::RENEW_AT_DAYS)), a missing one, and
//! one that does not cover every name of the endpoint is renewed on that edge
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
use forge_core::ingress::EdgeCertificate;
use forge_core::model::{AuditEvent, AuditOutcome, Site};
use forge_core::node_jobs::AppliedBy;
use forge_core::{EntityKind, EntityRef, ServerId, Timestamp};
use serde_json::{Value, json};
use tokio::sync::watch;

use super::{Sites, spec_of};
use crate::IngressResult;
use crate::profiles::Actor;

const PASS: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(3600);
const WAIT: Duration = Duration::from_secs(240);

/// A certificate that still misses names after a successful request is not
/// asked for again before this: something else manages it.
const ASK_FOR_NAMES_AGAIN: i64 = 7 * 24 * 3600 * 1000;

/// Whether to ask for a certificate with every name of the site now.
fn asks_for_names(cert: &EdgeCertificate, now: Timestamp) -> bool {
    let asked = cert.renewed_at.is_some_and(|t| now.0 - t.0 < ASK_FOR_NAMES_AGAIN);

    !cert.uncovered.is_empty() && (cert.renew_error.is_some() || !asked)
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
        let mut failed = false;

        for (edge, spec) in per {
            let key = edge.to_string();

            // The first look at this edge starts from an empty record.
            let known = EdgeCertificate::of(site, &key).unwrap_or_default();
            let mut cert = if force { known } else { self.read_certificate(actor, edge, spec.clone(), known).await };

            if force || cert.due() || asks_for_names(&cert, self.clock.now()) {
                let before = cert.days_left;
                cert = self.renew(actor, edge, spec, cert).await;

                // Missing names are asked for on the next pass, not every hour.
                failed |= cert.renew_error.is_some() && (force || cert.due());
                self.audit_renewal(site, actor, edge, (&cert, before, force)).await;
            }

            if !site.edge_status.is_object() {
                site.edge_status = json!({});
            }

            if !site.edge_status[&key].is_object() {
                site.edge_status[&key] = json!({});
            }

            site.edge_status[&key]["cert"] = json!(cert);
        }

        if let Err(e) = self.sites.put_site(site).await {
            tracing::warn!(error = %e, "saving certificate status failed");
        }

        failed
    }

    /// Reads the certificate on `edge`. What was `known` stays when the node
    /// does not answer.
    async fn read_certificate(
        &self,
        actor: &Actor,
        edge: ServerId,
        spec: forge_catalog::SiteSpec,
        known: EdgeCertificate,
    ) -> EdgeCertificate {
        let now = self.clock.now();
        let failed = |why: String| EdgeCertificate { error: Some(why), checked_at: Some(now), ..known.clone() };

        match self.site_command(actor, edge, SiteCommand::Status, spec).await {
            Ok(r) if r["status"] == "succeeded" => match EdgeCertificate::in_answer(&r) {
                Some(cert) => EdgeCertificate::read_again(Some(&known), cert, now).settled(),
                None => failed("the node did not say anything about the certificate".into()),
            },
            Ok(r) => failed(r["error"].as_str().unwrap_or("the node did not answer in time").to_owned()),
            Err(e) => failed((self.profiles.error_message)(e)),
        }
    }

    /// Renews the certificate on `edge` for the names the site has now.
    async fn renew(
        &self,
        actor: &Actor,
        edge: ServerId,
        spec: forge_catalog::SiteSpec,
        known: EdgeCertificate,
    ) -> EdgeCertificate {
        let now = self.clock.now();

        let why = match self.site_command(actor, edge, SiteCommand::Renew, spec).await {
            Ok(r) if r["status"] == "succeeded" => {
                let cert = match EdgeCertificate::in_answer(&r) {
                    Some(cert) => EdgeCertificate::read_again(Some(&known), cert, now),
                    None => known,
                };

                return EdgeCertificate { missing: false, renewed_at: Some(now), renew_error: None, ..cert };
            }
            Ok(r) => r["error"].as_str().unwrap_or("renewal did not finish").to_owned(),
            Err(e) => (self.profiles.error_message)(e),
        };

        EdgeCertificate { renew_error: Some(why), ..known }
    }

    /// Records a renewal: the certificate after it, the days left before and
    /// whether a person asked for it.
    async fn audit_renewal(
        &self,
        site: &Site,
        actor: &Actor,
        edge: ServerId,
        (cert, before, forced): (&EdgeCertificate, Option<i64>, bool),
    ) {
        let outcome = if cert.renew_error.is_none() { AuditOutcome::Success } else { AuditOutcome::Failure };
        let event = AuditEvent::new(
            actor.principal.to_string(),
            forge_core::audit_actions::SITE_CERTIFICATE_RENEW,
            EntityRef::new(EntityKind::Server, edge),
            outcome,
        )
        .in_org(Some(site.workspace_id))
        .with_details(json!({
            "site": site.name, "days_left_before": before, "forced": forced, "error": cert.renew_error,
            "automatic": !forced,
        }));

        if let Err(e) = self.audit.record(event).await {
            tracing::error!(error = %e, "audit write failed");
        }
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
    use super::*;

    #[test]
    fn names_are_asked_for_until_a_request_works() {
        let now = Timestamp(100 * 24 * 3600 * 1000);
        let missing = EdgeCertificate { uncovered: vec!["b.example.com".into()], ..Default::default() };
        assert!(!asks_for_names(&EdgeCertificate::default(), now));
        assert!(asks_for_names(&missing, now));

        let refused = EdgeCertificate { renew_error: Some("x".into()), renewed_at: Some(now), ..missing.clone() };
        assert!(asks_for_names(&refused, now), "the next pass tries again");

        // The request worked and changed nothing: Let's Encrypt allows five
        // certificates a week for the same names.
        let useless = EdgeCertificate { renewed_at: Some(Timestamp(now.0 - 1)), ..missing };
        assert!(!asks_for_names(&useless, now));
        assert!(asks_for_names(&useless, Timestamp(now.0 + ASK_FOR_NAMES_AGAIN)));
    }
}
