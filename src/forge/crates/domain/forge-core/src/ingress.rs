//! Ingress types shared by the control plane's crates (S10).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::Site;
use crate::{CertificateId, ServerId, Timestamp};

/// AAD binding a sealed certificate key to its certificate.
#[must_use]
pub fn certificate_aad(id: CertificateId) -> String {
    format!("tls-certificate:{id}")
}

/// Forge renews a Let's Encrypt certificate itself when this many days or
/// fewer are left.
pub const RENEW_AT_DAYS: i64 = 5;

const DAY_MS: i64 = 24 * 3600 * 1000;

/// Forge looks at each certificate every six hours. One nobody looked at for
/// this long is on an edge the site no longer uses.
const FORGOTTEN: i64 = 2 * DAY_MS;

/// What Forge knows of the Let's Encrypt certificate an edge serves for a
/// site. Kept in the site's `edge_status[edge].cert`; the node fills in what
/// it reads, the control plane when it asked and how a renewal went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EdgeCertificate {
    /// When it ends, as text in UTC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expiry: Option<String>,
    /// Whole days left when it was last read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days_left: Option<i64>,
    /// When it ends; missing from agents before 0.1.13.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_after: Option<Timestamp>,
    /// The names it covers; empty from agents before 0.1.13.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
    /// Names of the site it does not cover: HTTPS fails for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uncovered: Vec<String>,
    /// There is none on the edge.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// Why it could not be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renewed_at: Option<Timestamp>,
    /// Why the last renewal failed, until one works.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub renew_error: Option<String>,
}

/// What an operator has to know about a certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertificateState {
    Ok,
    /// The last renewal failed.
    RenewalFailed,
    /// It does not cover every name of the site.
    Incomplete,
    /// It ended.
    Expired,
}

impl CertificateState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::RenewalFailed => "renewal-failed",
            Self::Incomplete => "incomplete",
            Self::Expired => "expired",
        }
    }
}

impl EdgeCertificate {
    /// The record in an edge's entry of `edge_status`; `None` without one.
    #[must_use]
    pub fn of(site: &Site, edge: &str) -> Option<Self> {
        let cert = site.edge_status.get(edge)?.get("cert").filter(|c| c.is_object())?;

        // Only Forge writes these; an unreadable one is as good as none.
        serde_json::from_value(cert.clone()).ok()
    }

    /// The certificate in a node's answer to a site command; `None` when it
    /// says nothing about one (an apply by an agent before 0.1.13).
    #[must_use]
    pub fn in_answer(answer: &Value) -> Option<Self> {
        let cert = answer["result"].get("certificate").filter(|c| c.is_object())?;

        // One this server cannot read is one it was told nothing about.
        serde_json::from_value(cert.clone()).ok()
    }

    /// The record after the node answered with `read`: what is about the
    /// certificate is new, what is about renewals stays as `before`.
    #[must_use]
    pub fn read_again(before: Option<&Self>, read: Self, now: Timestamp) -> Self {
        let not_after = read.not_after.or_else(|| read.days_left.map(|d| Timestamp(now.0 + d * DAY_MS)));

        Self {
            checked_at: Some(now),
            renewed_at: before.and_then(|b| b.renewed_at),
            renew_error: before.and_then(|b| b.renew_error.clone()),
            not_after,
            ..read
        }
    }

    /// When it ends. A record from before 0.1.13 only has the days left.
    #[must_use]
    pub fn ends_at(&self) -> Option<Timestamp> {
        self.not_after.or_else(|| Some(Timestamp(self.checked_at?.0 + self.days_left? * DAY_MS)))
    }

    /// Forgets a failed renewal once the certificate is good again, whoever
    /// renewed it.
    #[must_use]
    pub fn settled(mut self) -> Self {
        let good = self.uncovered.is_empty() && !self.missing && self.days_left.is_some_and(|d| d > RENEW_AT_DAYS);

        if good {
            self.renew_error = None;
        }

        self
    }

    /// Whether it must be renewed now: it ends soon, or there is none.
    #[must_use]
    pub fn due(&self) -> bool {
        self.missing || self.days_left.is_some_and(|d| d <= RENEW_AT_DAYS)
    }

    #[must_use]
    pub fn state(&self) -> CertificateState {
        if !self.uncovered.is_empty() {
            CertificateState::Incomplete
        } else if self.renew_error.is_some() {
            CertificateState::RenewalFailed
        } else {
            CertificateState::Ok
        }
    }
}

/// The Let's Encrypt certificates of `site` at `now`, one for each edge it is
/// applied on and Forge has looked at.
#[must_use]
pub fn site_certificates(site: &Site, now: Timestamp) -> Vec<(ServerId, EdgeCertificate)> {
    if site.config["spec"]["tls"] != "acme" {
        return Vec::new();
    }

    site.edge_status
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, entry)| entry["status"] != "removed")
        .filter_map(|(edge, _)| Some((edge.parse().ok()?, EdgeCertificate::of(site, edge)?)))
        .filter(|(_, cert)| cert.checked_at.is_some_and(|t| now.0 - t.0 < FORGOTTEN))
        .collect()
}

/// The id of a site's certificate on one edge, where certificates are named
/// together with uploaded ones (alert rules).
#[must_use]
pub fn site_certificate_id(site: &str, edge: ServerId) -> String {
    format!("{site}@{edge}")
}

/// The site and edge of a [`site_certificate_id`]; `None` for the id of an
/// uploaded certificate.
#[must_use]
pub fn parse_site_certificate_id(id: &str) -> Option<(&str, ServerId)> {
    let (site, edge) = id.split_once('@')?;

    Some((site, edge.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn records_of_every_age_are_read() {
        let edge = ServerId::new();
        let gone = ServerId::new();
        let site = Site {
            id: "s1".into(),
            workspace_id: crate::WorkspaceId::new(),
            name: "shop".into(),
            config: json!({ "spec": { "tls": "acme" } }),
            edge_status: json!({
                "_applied_by": { "principal": "x" },
                edge.to_string(): { "status": "applied", "cert": {
                    "checked_at": 5, "days_left": 40, "expiry": "2027-02-08 12:00:00+00:00", "renew_error": null,
                } },
                gone.to_string(): { "status": "removed", "cert": { "days_left": 1 } },
            }),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        };
        assert!(site_certificates(&site, Timestamp(5 + FORGOTTEN)).is_empty(), "nobody looks at it any more");
        let found = site_certificates(&site, Timestamp(6));
        assert_eq!(found[0].1.ends_at(), Some(Timestamp(5 + 40 * DAY_MS)));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].0, found[0].1.days_left, found[0].1.state()), (edge, Some(40), CertificateState::Ok));

        let mut plain = site;
        plain.config = json!({ "spec": { "tls": "uploaded" } });
        assert!(site_certificates(&plain, Timestamp(6)).is_empty());

        let id = site_certificate_id("s1", edge);
        assert_eq!(parse_site_certificate_id(&id), Some(("s1", edge)));
        assert_eq!(parse_site_certificate_id(&CertificateId::new().to_string()), None);
    }

    #[test]
    fn renews_at_five_days_or_when_missing() {
        let left = |d: i64| EdgeCertificate { days_left: Some(d), ..Default::default() };
        assert!(!left(30).due() && !left(6).due());
        assert!(left(5).due() && left(-1).due());
        assert!(EdgeCertificate { missing: true, ..Default::default() }.due());
        let offline = EdgeCertificate { error: Some("agent offline".into()), ..Default::default() };
        assert!(!offline.due(), "unknown state: check again, do not hammer");

        let failed = |d: i64| EdgeCertificate { renew_error: Some("refused".into()), ..left(d) }.settled().renew_error;
        assert_eq!(failed(60), None, "certbot renewed it itself");
        assert!(failed(3).is_some());
    }

    #[test]
    fn a_new_reading_keeps_how_renewals_went() {
        let before = EdgeCertificate {
            missing: true,
            renew_error: Some("refused".into()),
            renewed_at: Some(Timestamp(1)),
            ..Default::default()
        };
        let read = EdgeCertificate { days_left: Some(4), ..Default::default() };
        let now = EdgeCertificate::read_again(Some(&before), read, Timestamp(9));
        assert!(!now.missing);
        assert_eq!((now.days_left, now.checked_at, now.renewed_at), (Some(4), Some(Timestamp(9)), Some(Timestamp(1))));
        assert_eq!(now.state(), CertificateState::RenewalFailed);
        assert_eq!(now.not_after, Some(Timestamp(9 + 4 * DAY_MS)), "an older agent only gives the days");

        let short = EdgeCertificate { uncovered: vec!["b.example.com".into()], ..now };
        assert_eq!(short.state().as_str(), "incomplete");
    }
}
