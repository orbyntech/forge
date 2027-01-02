//! The Let's Encrypt certificate of a site: issuing, what it covers, and
//! when to ask again.

use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_catalog::SiteSpec;
use forge_catalog::sites::{ACME_ROOT, covers};
use forge_core::{Clock, SystemClock};
use forge_pki::{ServedCertificate, served_certificate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::nginx::run;
use super::outside_certs::{RENEWAL_DIR, check_keeps_names};
use crate::fabric::error::{FabricError, FabricResult};

const CERTBOT: &str = "/usr/bin/certbot";

/// Where a refused request for more names is remembered.
const REFUSED_DIR: &str = "/etc/nginx/forge/acme";

/// Rollouts apply a site again and again; Let's Encrypt allows five refused
/// requests an hour for one name.
const ASK_AGAIN: Duration = Duration::from_secs(3600);

/// Longest reason kept for one name.
const MAX_REASON: usize = 300;

/// The directory name certbot keeps the site's certificate under.
fn cert_name(spec: &SiteSpec) -> String {
    spec.domains.first().map(|d| d.trim_start_matches("*.").to_owned()).unwrap_or_default()
}

/// The site's domains that `cert` does not cover.
fn uncovered(spec: &SiteSpec, cert: &ServedCertificate) -> Vec<String> {
    spec.domains.iter().filter(|d| !covers(&cert.domains, d)).cloned().collect()
}

/// Issues (or, with `force`, renews) the certificate over HTTP-01, for the
/// names the site has now.
pub(super) async fn issue(spec: &SiteSpec, force: bool) -> FabricResult<String> {
    if !Path::new(CERTBOT).exists() {
        return Err(FabricError::NoCertbot);
    }

    let name = cert_name(spec);

    if let Some(cert) = served(spec)? {
        check_keeps_names(Path::new(RENEWAL_DIR), &name, &cert.domains, spec)?;
    }

    let mut args = vec![
        "certonly",
        "--webroot",
        "-w",
        ACME_ROOT,
        "--non-interactive",
        "--agree-tos",
        "--renew-with-new-domains",
        "--cert-name",
        &name,
        "-m",
        &spec.acme_email,
    ];

    if force {
        args.push("--force-renewal");
    }

    for d in &spec.domains {
        args.push("-d");
        args.push(d);
    }

    let out = run("certbot", &args).await.map_err(|e| FabricError::CertbotFailed(Box::new(e)))?;

    Ok(out.lines().rev().take(4).collect::<Vec<_>>().join("\n"))
}

/// The certificate the site serves; `None` when there is no file yet.
fn served(spec: &SiteSpec) -> FabricResult<Option<ServedCertificate>> {
    let path = format!("{}/fullchain.pem", spec.cert_dir());

    match std::fs::read_to_string(&path) {
        Ok(pem) => served_certificate(&pem)
            .map(Some)
            .map_err(|e| FabricError::file(path, std::io::Error::new(std::io::ErrorKind::InvalidData, e))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(FabricError::file(path, e)),
    }
}

/// The certificate's state as the control plane keeps it.
fn describe(spec: &SiteSpec, cert: &ServedCertificate, now_ms: i64) -> Value {
    // A certificate that ended an hour ago has -1 days left, not 0.
    let days = (cert.not_after - now_ms).div_euclid(24 * 3600 * 1000);

    json!({
        "expiry": cert.expiry,
        "days_left": days,
        "not_after": cert.not_after,
        "domains": cert.domains,
        "uncovered": uncovered(spec, cert),
    })
}

/// The state of the Let's Encrypt certificate the site serves.
pub(super) fn certificate(spec: &SiteSpec) -> Value {
    match served(spec) {
        Ok(Some(cert)) => describe(spec, &cert, SystemClock.now().0),
        Ok(None) => json!({ "missing": true }),
        Err(e) => json!({ "error": e.to_string() }),
    }
}

/// `(name, reason)` of each name Let's Encrypt refused, from certbot's report.
fn refused_names(report: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();

    for line in report.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("Domain:") {
            out.push((name.trim().to_owned(), String::new()));
        } else if let Some((detail, (_, reason))) = line.strip_prefix("Detail:").zip(out.last_mut()) {
            *reason = detail.trim().chars().take(MAX_REASON).collect();
        }
    }

    out
}

/// A refused request: for which names, and what the operator reads.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Refused {
    domains: Vec<String>,
    warning: String,
}

fn refused_file(spec: &SiteSpec) -> PathBuf {
    Path::new(REFUSED_DIR).join(format!("{}.json", spec.name))
}

/// The refusal in `file`, if it is about the site's names and still fresh.
fn fresh_refusal(file: &Path, spec: &SiteSpec) -> Option<Refused> {
    let age = file.metadata().ok()?.modified().ok()?.elapsed().ok()?;

    // An unreadable note only means asking once more.
    let r: Refused = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;

    (age < ASK_AGAIN && r.domains == spec.domains).then_some(r)
}

/// Forgets a refusal, so the next apply asks at once.
pub(super) fn forget_refusal(spec: &SiteSpec) {
    // Nothing to forget is the usual case.
    let _ = std::fs::remove_file(refused_file(spec));
}

/// What the operator reads when `missing` could not be added.
fn refusal(cert: &ServedCertificate, missing: &[String], report: &str) -> String {
    let why: Vec<String> = refused_names(report)
        .into_iter()
        .map(|(name, reason)| if reason.is_empty() { name } else { format!("{name} ({reason})") })
        .collect();

    let why = if why.is_empty() {
        report.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no reason given").trim().to_owned()
    } else {
        format!("Let's Encrypt could not confirm {}", why.join(", "))
    };

    format!(
        "HTTPS does not work for {} yet: {why}. The certificate for {} stays in use. Forge asks again within a few \
         hours; \"Renew now\" asks at once",
        missing.join(", "),
        cert.domains.join(", ")
    )
}

/// What a check of the names did.
#[derive(Debug, Default)]
pub(super) struct Extended {
    /// A new certificate is there: Nginx has to read it.
    pub(super) changed: bool,
    pub(super) log: String,
    pub(super) warning: Option<String>,
}

/// Asks for a new certificate when the one there does not cover every name
/// of the site. The old one stays in use when that fails, and the apply goes
/// on with a warning: the other names keep working.
pub(super) async fn extend(spec: &SiteSpec) -> FabricResult<Extended> {
    let Some(cert) = served(spec)? else { return Ok(Extended::default()) };
    let missing = uncovered(spec, &cert);
    let file = refused_file(spec);

    if missing.is_empty() {
        forget_refusal(spec);
        return Ok(Extended::default());
    }

    if let Some(r) = fresh_refusal(&file, spec) {
        return Ok(Extended { warning: Some(r.warning), ..Extended::default() });
    }

    match issue(spec, false).await {
        Ok(log) => {
            forget_refusal(spec);
            let left = served(spec)?.map_or(missing, |c| uncovered(spec, &c));
            let warning = (!left.is_empty()).then(|| {
                format!(
                    "certbot answered without an error, but {} still does not cover {}: something else on this node \
                     manages that certificate",
                    spec.cert_dir(),
                    left.join(", ")
                )
            });

            Ok(Extended { changed: true, log, warning })
        }
        Err(e) => {
            let r = Refused { domains: spec.domains.clone(), warning: refusal(&cert, &missing, &e.to_string()) };
            let saved = serde_json::to_vec(&r)
                .map_err(std::io::Error::other)
                .and_then(|text| std::fs::create_dir_all(REFUSED_DIR).and_then(|()| std::fs::write(&file, text)));

            if let Err(e) = saved {
                tracing::warn!(error = %e, "could not remember a refused certificate request");
            }

            Ok(Extended { warning: Some(r.warning), ..Extended::default() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "certbot failed:\nSome challenges have failed.\n\
        Certbot failed to authenticate some domains (authenticator: webroot). The Certificate Authority reported these problems:\n  \
        Domain: b.example.com\n  Type:   dns\n  Detail: DNS problem: NXDOMAIN looking up A for b.example.com\n\n\
        Hint: The Certificate Authority failed to download the temporary challenge files.\n";

    fn site(domains: &[&str]) -> SiteSpec {
        serde_json::from_value(json!({
            "name": "shop", "domains": domains, "upstreams": ["192.0.2.10:80"], "tls": "acme",
            "acme_email": "ops@example.com",
        }))
        .unwrap()
    }

    fn cert(domains: &[&str]) -> ServedCertificate {
        ServedCertificate {
            domains: domains.iter().map(|d| (*d).to_owned()).collect(),
            not_after: 90 * 24 * 3_600_000,
            expiry: "1970-04-01 00:00:00+00:00".into(),
        }
    }

    #[test]
    fn a_certificate_names_the_domains_it_does_not_cover() {
        let s = site(&["a.example.com", "b.example.com", "c.example.net"]);
        let v = describe(&s, &cert(&["a.example.com", "*.example.net"]), 3_600_000);
        assert_eq!(v["uncovered"], json!(["b.example.com"]));
        assert_eq!((v["days_left"].as_i64(), v["expiry"].as_str()), (Some(89), Some("1970-04-01 00:00:00+00:00")));

        let ended = describe(&s, &cert(&[]), 90 * 24 * 3_600_000 + 1);
        assert_eq!(ended["days_left"], -1);
    }

    #[test]
    fn a_refusal_names_the_domain_the_reason_and_what_still_works() {
        assert_eq!(refused_names(REPORT)[0].0, "b.example.com");
        let w = refusal(&cert(&["a.example.com"]), &["b.example.com".into()], REPORT);

        for part in ["not work for b.example.com yet", "NXDOMAIN", "certificate for a.example.com stays", "Renew now"] {
            assert!(w.contains(part), "{part}: {w}");
        }

        let other = refusal(&cert(&["a.example.com"]), &["b.example.com".into()], "certbot failed:\nno space left\n");
        assert!(other.contains("yet: no space left."), "{other}");
    }

    /// Rollouts must not use up the requests Let's Encrypt allows.
    #[test]
    fn a_refusal_counts_for_the_same_names_and_one_hour() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("shop.json");
        let s = site(&["a.example.com", "b.example.com"]);
        assert_eq!(fresh_refusal(&file, &s), None);

        let r = Refused { domains: s.domains.clone(), warning: "w".into() };
        std::fs::write(&file, serde_json::to_vec(&r).unwrap()).unwrap();
        assert_eq!(fresh_refusal(&file, &s), Some(r));
        assert_eq!(fresh_refusal(&file, &site(&["a.example.com"])), None, "other names: ask");

        let old = std::time::SystemTime::now() - ASK_AGAIN;
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
        assert_eq!(fresh_refusal(&file, &s), None);
    }
}
