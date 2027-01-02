//! Validating a site spec.

use super::*;

impl SiteSpec {
    /// Checks the spec before it is rendered.
    pub fn validate(&self) -> Result<(), String> {
        if !crate::apps::valid_slug(&self.name, 60) {
            return Err("site name: lowercase letters, digits and dashes".into());
        }

        if self.domains.is_empty() || self.domains.len() > 50 {
            return Err("between 1 and 50 domains".into());
        }

        if let Some(d) = self.domains.iter().find(|d| !valid_domain(d)) {
            return Err(format!("invalid domain `{d}`"));
        }

        if self.http_port == 0 || self.https_port == 0 || self.http_port == self.https_port {
            return Err("HTTP and HTTPS ports: two different ports 1–65535".into());
        }

        features::check_kind(
            self.kind,
            &self.upstreams,
            &self.standby,
            self.redirect.as_ref(),
            self.static_root.as_ref(),
        )?;

        if !self.kind.proxies() && (!self.upstreams.is_empty() || !self.standby.is_empty()) {
            return Err("a redirect or static site has no upstreams".into());
        }

        self.proxy.validate_default()?;

        check_weights(&self.weights, &self.upstreams)?;
        check_standby(self.balance, &self.standby)?;

        if self.rules.len() > 50 {
            return Err("at most 50 path rules".into());
        }

        let mut paths = std::collections::BTreeSet::new();

        for r in &self.rules {
            r.validate()?;

            if let Some(a) = &r.access {
                a.check_opens(&r.path, !self.access.allow.is_empty())?;
            }

            if !paths.insert((r.match_kind as u8, r.path.as_str())) {
                return Err(format!("two rules for `{}`", r.path));
            }
        }

        if self.redirects.len() > 100 {
            return Err("at most 100 redirects".into());
        }

        for r in &self.redirects {
            r.validate(&self.domains)?;

            if r.is_path() && !paths.insert((MatchKind::Exact as u8, r.from.as_str())) {
                return Err(format!("`{}` is both a redirect and an exact rule", r.from));
            }
        }

        features::validate_features(self.cache.as_ref(), self.gzip.as_ref(), &self.access)?;
        self.headers.validate()?;

        if let Some(page) = &self.unavailable {
            page.validate()?;
        }

        if self.tls == Tls::Acme {
            if self.domains.iter().any(|d| d.starts_with("*.")) {
                return Err("wildcard domains need DNS-01; use TLS off or explicit names".into());
            }

            if self.http_port != 80 {
                return Err("Let's Encrypt validates on port 80: keep the HTTP port at 80".into());
            }

            if !self.acme_email.contains('@')
                || self.acme_email.len() > 254
                || self.acme_email.contains([' ', '\n', ';', '\'', '"'])
            {
                return Err("a contact email is required for Let's Encrypt".into());
            }
        }

        if self.tls == Tls::Uploaded && self.cert_id.is_empty() {
            return Err("choose an uploaded certificate".into());
        }

        if self.tls != Tls::Uploaded && self.material.is_some() {
            return Err("certificate material without an uploaded certificate".into());
        }

        if let Some(m) = &self.material
            && (!m.chain_pem.contains("BEGIN CERTIFICATE")
                || !m.key_pem.contains("PRIVATE KEY")
                || m.chain_pem.len() > 64 * 1024
                || m.key_pem.len() > 16 * 1024)
        {
            return Err("invalid certificate material".into());
        }

        if self.acme_peers.len() > 16 || self.acme_peers.iter().any(|p| !valid_upstream(p) && !valid_domain(p)) {
            return Err("invalid ACME peers".into());
        }

        if self.max_body_mb == 0 || self.max_body_mb > 10_240 {
            return Err("max body size: 1–10240 MB".into());
        }

        if self.rate_burst > 100_000 {
            return Err("burst: 0–100000 requests".into());
        }

        if !matches!(self.access_log.as_str(), "" | "combined" | "json" | "off") {
            return Err("access_log must be combined, json or off".into());
        }

        if self.access_log_mask_keys.len() > MAX_MASK_KEYS {
            return Err(format!("access log: at most {MAX_MASK_KEYS} extra keys to mask"));
        }

        if let Some(k) = self.access_log_mask_keys.iter().find(|k| !valid_query_key(k)) {
            return Err(format!("access log: `{k}` is not a query key (letters, digits, `_`, `-` and `.`, up to 64)"));
        }

        self.check_custom().map_err(|e| format!("custom configuration, {e}"))
    }

    /// Checks the custom configuration file alone (line and directive of the
    /// first refusal), for live checks while editing.
    pub fn check_custom(&self) -> Result<(), CustomError> {
        check_custom(&self.custom, Some(self))
    }

    /// Whether a custom statement only points at this endpoint's own managed
    /// files: `auth_basic_user_file` at its `htpasswd`, `access_log` and
    /// `error_log` at its log files.
    pub(crate) fn managed_file_ok(&self, words: &[String]) -> bool {
        let up = self.upstream_name();

        match words {
            [d, path] if d == "auth_basic_user_file" => *path == self.htpasswd_path(),
            [d, path] if d == "access_log" => *path == self.access_log_path(),
            [d, path, format] if d == "access_log" => {
                *path == self.access_log_path()
                    && (format == "combined" || format.strip_prefix(&up).is_some_and(|f| f.starts_with('_')))
            }
            [d, path] if d == "error_log" => *path == self.error_log_path(),
            [d, path, level] if d == "error_log" => {
                *path == self.error_log_path()
                    && matches!(level.as_str(), "debug" | "info" | "notice" | "warn" | "error" | "crit")
            }
            _ => false,
        }
    }
}
