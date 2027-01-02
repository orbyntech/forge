//! What an operator should know about an endpoint that Nginx itself accepts.

use super::*;

/// Query keys that hold a secret wherever they appear. Shorter than
/// [`SECRET_QUERY_KEYS`]: `code` and `key` are often harmless.
const TELLING_KEYS: [&str; 9] = [
    "access_token",
    "id_token",
    "token",
    "password",
    "sig",
    "signature",
    "X-Amz-Signature",
    "X-Amz-Credential",
    "X-Amz-Security-Token",
];

/// The keys of secrets that lines of an access log hold in clear. Never the
/// values.
#[must_use]
pub fn secret_keys_in(log: &str) -> Vec<&'static str> {
    let mut found = [false; TELLING_KEYS.len()];

    for request in log.lines().filter_map(|l| l.split_once('?').map(|(_, rest)| rest)) {
        // The query ends where the request line goes on.
        let query = request.split([' ', '"']).next().unwrap_or("");

        for (key, value) in query.split('&').filter_map(|p| p.split_once('=')) {
            if value.is_empty() || value == "***" {
                continue;
            }

            if let Some(i) = TELLING_KEYS.iter().position(|k| k.eq_ignore_ascii_case(key)) {
                found[i] = true;
            }
        }
    }

    TELLING_KEYS.into_iter().zip(found).filter_map(|(k, hit)| hit.then_some(k)).collect()
}

impl SiteSpec {
    /// Whether the endpoint uses an option that only agents with the
    /// `site_options` fact read; older ones refuse the whole endpoint.
    #[must_use]
    pub fn uses_new_options(&self) -> bool {
        let proxy = |p: &ProxyOptions| !p.request_buffering || p.send_timeout_s.is_some();
        let rule =
            |r: &RouteRule| proxy(&r.proxy) || r.access.is_some() || r.rate_limit.is_some() || !is_zero(&r.rate_burst);

        proxy(&self.proxy)
            || self.rules.iter().any(rule)
            || self.default_site
            || !self.ignore_invalid_headers
            || !self.headers.is_default()
            || self.maintenance
            || self.unavailable.is_some()
    }

    /// An `allow` or `deny` of the custom configuration that can never have
    /// an effect: the endpoint's allow list ends with "deny everybody else",
    /// and Nginx stops at the first rule that matches.
    #[must_use]
    pub fn unreachable_access_rule(&self) -> Option<CustomError> {
        if self.access.allow.is_empty() {
            return None;
        }

        let rule = statements(&self.custom)
            .ok()?
            .into_iter()
            .find(|s| s.parent.is_none() && s.words.first().is_some_and(|w| w == "allow" || w == "deny"))?;

        Some(CustomError {
            line: rule.line,
            message: format!(
                "`{}` has no effect here, because the allow list of this endpoint refuses everybody else first. Add \
                 the address under Access, or give one path its own access rules",
                rule.words.join(" ")
            ),
            directive: rule.words.into_iter().next(),
        })
    }

    /// What the custom configuration changes without saying so. An apply
    /// goes on with these.
    #[must_use]
    pub fn custom_warnings(&self) -> Vec<String> {
        let mut out: Vec<String> =
            self.unreachable_access_rule().map(|e| format!("custom configuration, {e}")).into_iter().collect();
        let sends_headers = !self.headers.is_default() || (self.hsts && self.tls != Tls::Off);

        // One `add_header` in a location switches off those of the server.
        let own =
            statements(&self.custom).ok().into_iter().flatten().find(|s| {
                s.parent.as_deref() == Some("location") && s.words.first().is_some_and(|w| w == "add_header")
            });

        if let Some(s) = own.filter(|_| sends_headers) {
            out.push(format!(
                "custom configuration, line {}: a path with its own `add_header` does not send the security headers of \
                 this endpoint; repeat them there if the path needs them",
                s.line
            ));
        }

        out
    }

    /// Replaces the word `private` in every allow list with
    /// [`PRIVATE_RANGES`] (see [`AccessSpec::expand_private`]).
    pub fn expand_private(&mut self) {
        self.access.expand_private();

        for access in self.rules.iter_mut().filter_map(|r| r.access.as_mut()) {
            features::expand_private(&mut access.allow);
        }
    }
}
