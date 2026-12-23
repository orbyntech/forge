//! Certbot certificates made outside Forge that a site can stop renewing.
//!
//! A site's port 80 server block answers HTTP-01 challenges from
//! [`ACME_ROOT`]. A certificate that lists one of its domains and puts its
//! challenges in another webroot then fails its next renewal (D-294).

use std::path::Path;

use forge_catalog::SiteSpec;
use forge_catalog::sites::ACME_ROOT;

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
    fn names_match_exactly_or_by_wildcard() {
        assert!(answers("Shop.example.com", "shop.example.com"));
        assert!(answers("*.example.com", "a.b.example.com"));
        assert!(!answers("*.example.com", "example.com"));
        assert!(!answers("*.example.com", "badexample.com"));
    }
}
