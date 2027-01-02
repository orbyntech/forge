//! Certbot certificates made outside Forge that a site can stop renewing.
//!
//! A site's port 80 server block answers HTTP-01 challenges from
//! [`ACME_ROOT`]. A certificate that lists one of its domains and puts its
//! challenges in another webroot then fails its next renewal (D-294).

use std::path::Path;

use forge_catalog::SiteSpec;
use forge_catalog::sites::{ACME_ROOT, covers};

use crate::fabric::error::{FabricError, FabricResult};

/// Where certbot keeps one configuration per certificate.
pub(super) const RENEWAL_DIR: &str = "/etc/letsencrypt/renewal";

/// `(domain, webroot)` entries of a renewal configuration's `webroot_map`.
fn webroots(conf: &str) -> Vec<(&str, &str)> {
    conf.lines()
        .map(str::trim)
        .skip_while(|l| *l != "[[webroot_map]]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(domain, root)| (domain.trim(), root.trim()))
        .collect()
}

/// Whether the certificate with renewal configuration `conf` is one Forge
/// asked for: its challenges go to [`ACME_ROOT`].
fn made_by_forge(conf: &str) -> bool {
    let forges = |root: &str| root.trim_end_matches([',', '/']) == ACME_ROOT;
    let roots = webroots(conf);

    if !roots.is_empty() {
        return roots.iter().all(|(_, root)| forges(root));
    }

    // Without a map, certbot uses this path for every name.
    conf.lines()
        .filter_map(|l| l.split_once('='))
        .any(|(key, root)| key.trim() == "webroot_path" && forges(root.trim()))
}

/// Refuses to ask for a new certificate `cert` when the one there, for
/// `covered`, was made outside Forge and also covers names `spec` does not
/// have: certbot would drop them for whoever else uses it.
pub(super) fn check_keeps_names(dir: &Path, cert: &str, covered: &[String], spec: &SiteSpec) -> FabricResult<()> {
    let extra: Vec<&str> = covered.iter().filter(|d| !covers(&spec.domains, d)).map(String::as_str).collect();
    let path = dir.join(format!("{cert}.conf"));

    if extra.is_empty() {
        return Ok(());
    }

    match std::fs::read_to_string(&path) {
        Ok(conf) if made_by_forge(&conf) => Ok(()),
        Ok(_) => Err(FabricError::WouldDropNames { cert: cert.to_owned(), names: extra.join(", ") }),

        // Certbot does not know the certificate, so it leaves it alone.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(FabricError::file(path.display().to_string(), e)),
    }
}

/// Whether a server named `name` (`*.` allowed) answers for `domain`.
fn answers(name: &str, domain: &str) -> bool {
    let (name, domain) = (name.to_ascii_lowercase(), domain.to_ascii_lowercase());

    match name.strip_prefix("*.") {
        Some(parent) => domain.strip_suffix(parent).is_some_and(|d| d.len() > 1 && d.ends_with('.')),
        None => name == domain,
    }
}

/// The warning for certificate `cert` with configuration `conf`, if `names`
/// (the site's server names) take over any of its challenges.
fn warning(cert: &str, conf: &str, names: &[&str]) -> Option<String> {
    let hit: Vec<(&str, &str)> = webroots(conf)
        .into_iter()
        .filter(|(domain, root)| {
            root.trim_end_matches('/') != ACME_ROOT && names.iter().any(|name| answers(name, domain))
        })
        .collect();
    let (_, root) = hit.first()?;
    let domains = hit.iter().map(|(d, _)| *d).collect::<Vec<_>>().join(", ");

    Some(format!(
        "certificate `{cert}` was made outside Forge and renews {domains} through {root}; this endpoint now answers \
         those challenges from {ACME_ROOT}, so its next renewal can fail. Reissue it with {ACME_ROOT} as the webroot \
         of these domains, or delete it when nothing uses it"
    ))
}

/// One warning for each certificate in `dir` that applying `spec` can stop
/// from renewing. Unreadable files are logged and skipped: a warning never
/// fails an apply.
pub(super) async fn outside_certificates(dir: &Path, spec: &SiteSpec) -> Vec<String> {
    // Challenges always arrive on port 80.
    if spec.http_port != 80 {
        return Vec::new();
    }

    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            tracing::warn!(error = %e, "could not read certbot's renewal configurations");
            return Vec::new();
        }
    };

    let names: Vec<&str> = spec.domains.iter().map(String::as_str).collect();
    let mut out = Vec::new();

    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "conf") {
            continue;
        }

        let Some(cert) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };

        match tokio::fs::read_to_string(&path).await {
            Ok(conf) => out.extend(warning(&cert, &conf, &names)),
            Err(e) => tracing::warn!(error = %e, certificate = %cert, "could not read a renewal configuration"),
        }
    }

    out.sort();

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(root: &str, domains: &[&str]) -> String {
        let map: String = domains.iter().map(|d| format!("{d} = {root}\n")).collect();
        format!(
            "version = 2.1.0\ncert = /etc/letsencrypt/live/x/cert.pem\n[renewalparams]\nauthenticator = webroot\n\
             webroot_path = {root},\n[[webroot_map]]\n{map}"
        )
    }

    fn site(domains: &[&str], http_port: u16) -> SiteSpec {
        serde_json::from_value(serde_json::json!({
            "name": "shop", "domains": domains, "upstreams": ["192.0.2.10:8080"],
            "http_port": http_port,
        }))
        .unwrap()
    }

    #[tokio::test]
    async fn an_outside_certificate_on_a_site_domain_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: String| std::fs::write(dir.path().join(name), text).unwrap();
        put("old-shop.conf", conf("/var/www/html", &["shop.example.com", "other.example.net"]));
        put("forge.conf", conf(ACME_ROOT, &["shop.example.com"]));
        put("forge-slash.conf", conf("/var/www/forge-acme/", &["shop.example.com"]));
        put("elsewhere.conf", conf("/var/www/html", &["blog.example.com"]));
        put("nginx.conf", "[renewalparams]\nauthenticator = nginx\n".into());
        put("old-shop.conf.bak", conf("/var/www/html", &["shop.example.com"]));

        let w = outside_certificates(dir.path(), &site(&["shop.example.com"], 80)).await;
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("`old-shop`") && w[0].contains("shop.example.com through /var/www/html"), "{w:?}");
        assert!(!w[0].contains("other.example.net"), "only the site's domains: {w:?}");

        let wild = outside_certificates(dir.path(), &site(&["*.example.com"], 80)).await;
        assert_eq!(wild.len(), 2, "a wildcard site answers for its subdomains: {wild:?}");
        assert!(outside_certificates(dir.path(), &site(&["shop.example.com"], 8080)).await.is_empty(), "not port 80");
        assert!(outside_certificates(&dir.path().join("none"), &site(&["shop.example.com"], 80)).await.is_empty());
    }

    #[test]
    fn a_certificate_others_use_keeps_its_names() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: String| std::fs::write(dir.path().join(name), text).unwrap();
        let covered = ["shop.example.com".to_owned(), "mail.example.com".to_owned()];
        let shop = site(&["shop.example.com", "new.example.com"], 80);
        let check = |covered: &[String]| check_keeps_names(dir.path(), "shop.example.com", covered, &shop);
        assert!(check(&covered).is_ok(), "certbot has no such certificate");

        for outside in [
            conf("/var/www/html", &["shop.example.com", "mail.example.com"]),
            "[renewalparams]\nauthenticator = nginx\n".into(),
            "[renewalparams]\nauthenticator = webroot\nwebroot_path = /var/www/html,\n".into(),
        ] {
            put("shop.example.com.conf", outside);
            let e = check(&covered).unwrap_err().to_string();
            assert!(e.contains("`shop.example.com`") && e.contains("also covers mail.example.com, which"), "{e}");
            assert!(check(&covered[..1]).is_ok(), "no name is lost");
        }

        // A name taken off the endpoint leaves Forge's own certificate.
        for own in [
            conf(ACME_ROOT, &["shop.example.com", "mail.example.com"]),
            format!("[renewalparams]\nauthenticator = webroot\nwebroot_path = {ACME_ROOT},\n"),
        ] {
            put("shop.example.com.conf", own);
            assert!(check(&covered).is_ok());
        }
    }

    #[test]
    fn names_match_exactly_or_by_wildcard() {
        assert!(answers("Shop.example.com", "shop.example.com"));
        assert!(answers("*.example.com", "a.b.example.com"));
        assert!(!answers("*.example.com", "example.com"));
        assert!(!answers("*.example.com", "badexample.com"));
    }
}
