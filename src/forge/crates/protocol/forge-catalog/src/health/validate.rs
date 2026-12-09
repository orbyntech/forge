//! Validation of a health policy and its checks.

use std::collections::HashSet;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use super::*;

/// No host, `localhost`, or a loopback address in any spelling.
#[must_use]
pub fn workload_host(host: &str) -> bool {
    host.is_empty() || host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| canonical(ip).is_loopback())
}

/// One problem, with the field it belongs to (`readiness[0].probe.port`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl Probe {
    /// Exec and shell probes run code on the node.
    #[must_use]
    pub const fn runs_code(&self) -> bool {
        matches!(self, Probe::Exec(_) | Probe::Shell(_))
    }

    /// The explicit remote host, if the probe targets one.
    #[must_use]
    pub fn remote_host(&self) -> Option<&str> {
        match self {
            Probe::Http(h) if !h.host.is_empty() => Some(&h.host),
            Probe::Tcp(t) if !t.host.is_empty() => Some(&t.host),
            _ => None,
        }
    }
}

impl HealthPolicy {
    #[must_use]
    /// Nothing configured and the default checks on (the stored form is
    /// then no policy at all).
    pub fn is_empty(&self) -> bool {
        self.default_checks && self.startup.is_empty() && self.readiness.is_empty() && self.liveness.is_empty()
    }

    /// Every check with its purpose.
    pub fn checks(&self) -> impl Iterator<Item = (Purpose, &Check)> {
        self.startup
            .iter()
            .map(|c| (Purpose::Startup, c))
            .chain(self.readiness.iter().map(|c| (Purpose::Readiness, c)))
            .chain(self.liveness.iter().map(|c| (Purpose::Liveness, c)))
    }

    /// Whether any check runs code (exec or shell).
    #[must_use]
    pub fn runs_code(&self) -> bool {
        self.checks().any(|(_, c)| c.probe.runs_code())
    }

    /// Every problem, empty when valid.
    #[must_use]
    pub fn validate(&self) -> Vec<FieldError> {
        let mut errs = Vec::new();

        for (purpose, list) in [
            (Purpose::Startup, &self.startup),
            (Purpose::Readiness, &self.readiness),
            (Purpose::Liveness, &self.liveness),
        ] {
            if list.len() > MAX_CHECKS {
                errs.push(err(purpose.as_str(), format!("at most {MAX_CHECKS} checks")));
            }

            let mut names = HashSet::new();

            for (i, c) in list.iter().enumerate() {
                let at = format!("{}[{i}]", purpose.as_str());

                if !names.insert(c.name.as_str()) {
                    errs.push(err(&format!("{at}.name"), format!("`{}` is used twice", c.name)));
                }

                c.validate(purpose, &at, &mut errs);
            }
        }

        errs
    }
}

pub(super) fn err(field: &str, message: impl Into<String>) -> FieldError {
    FieldError { field: field.into(), message: message.into() }
}

/// A check name: lowercase letters, digits and dashes, at most 40.
#[must_use]
pub fn valid_check_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// Header names that carry credentials: plain values are refused.
fn sensitive_header(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["authorization", "proxy-authorization", "cookie"].contains(&n.as_str())
        || ["token", "secret", "key", "password", "auth"].iter().any(|w| n.contains(w))
}

fn valid_vault_ref(s: &str) -> bool {
    s.strip_prefix("vault:").is_some_and(|id| {
        !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

fn check_exit_codes(codes: &[i32], at: &str, errs: &mut Vec<FieldError>) {
    if codes.is_empty() || codes.len() > 16 || codes.iter().any(|c| !(0..=255).contains(c)) {
        errs.push(err(&format!("{at}.expected_exit_codes"), "1 to 16 exit codes between 0 and 255"));
    }
}

impl Check {
    fn validate(&self, purpose: Purpose, at: &str, errs: &mut Vec<FieldError>) {
        if !valid_check_name(&self.name) {
            errs.push(err(&format!("{at}.name"), "lowercase letters, digits and dashes, at most 40"));
        }

        if !(1..=3600).contains(&self.period_secs) {
            errs.push(err(&format!("{at}.period_secs"), "between 1 and 3600 seconds"));
        }

        if self.timeout_secs == 0 || self.timeout_secs >= self.period_secs.max(1) {
            errs.push(err(&format!("{at}.timeout_secs"), "at least 1 second and shorter than the period"));
        }

        if self.initial_delay_secs > 3600 {
            errs.push(err(&format!("{at}.initial_delay_secs"), "at most 3600 seconds"));
        }

        if !(1..=100).contains(&self.failure_threshold) {
            errs.push(err(&format!("{at}.failure_threshold"), "between 1 and 100"));
        }

        let max_success = if purpose == Purpose::Readiness { 100 } else { 1 };
        if !(1..=max_success).contains(&self.success_threshold) {
            errs.push(err(
                &format!("{at}.success_threshold"),
                if max_success == 1 { "must be 1 for startup and liveness checks" } else { "between 1 and 100" },
            ));
        }

        if !self.required && purpose != Purpose::Readiness {
            errs.push(err(&format!("{at}.required"), "only readiness checks can be optional"));
        }

        let p = format!("{at}.probe");

        match &self.probe {
            Probe::Http(h) => {
                check_host(&h.host, h.allow_remote_host, &p, errs);

                if h.port == 0 {
                    errs.push(err(&format!("{p}.port"), "between 1 and 65535"));
                }

                if !h.path.starts_with('/') || h.path.len() > 2048 || h.path.chars().any(char::is_control) {
                    errs.push(err(
                        &format!("{p}.path"),
                        "starts with `/`, at most 2048 characters, no control characters",
                    ));
                }

                if h.expected_statuses.is_empty()
                    || h.expected_statuses.len() > 10
                    || h.expected_statuses.iter().any(|r| r.from < 100 || r.to > 599 || r.from > r.to)
                {
                    errs.push(err(&format!("{p}.expected_statuses"), "1 to 10 ranges within 100–599"));
                }

                if !h.server_name.is_empty() && !valid_host(&h.server_name) {
                    errs.push(err(&format!("{p}.server_name"), "not a valid host name"));
                }

                // A vault value goes in clear text, or to a peer nobody
                // verified, only to the workload itself.
                if h.has_secret() && !h.targets_workload() && !h.verified_tls() {
                    let field = if h.scheme == Scheme::Https { "tls_verify" } else { "scheme" };
                    errs.push(err(
                        &format!("{p}.{field}"),
                        "a vault secret is sent to another host only over HTTPS with certificate verification",
                    ));
                }

                if h.headers.len() > MAX_HEADERS {
                    errs.push(err(&format!("{p}.headers"), format!("at most {MAX_HEADERS} headers")));
                }

                for (j, hd) in h.headers.iter().enumerate() {
                    let hp = format!("{p}.headers[{j}]");
                    let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
                    if hd.name.is_empty() || hd.name.len() > 64 || !hd.name.bytes().all(token) {
                        errs.push(err(&format!("{hp}.name"), "not a valid header name"));
                    }

                    match (&hd.value, &hd.secret) {
                        (Some(_), Some(_)) | (None, None) => {
                            errs.push(err(&hp, "set either a value or a vault secret"));
                        }
                        (Some(v), None) => {
                            if sensitive_header(&hd.name) {
                                errs.push(err(
                                    &format!("{hp}.value"),
                                    "credentials must be a vault secret, not a plain value",
                                ));
                            }

                            if v.len() > 1024 || v.chars().any(char::is_control) {
                                errs.push(err(
                                    &format!("{hp}.value"),
                                    "at most 1024 characters, no control characters",
                                ));
                            }
                        }
                        (None, Some(s)) => {
                            if !valid_vault_ref(s) {
                                errs.push(err(&format!("{hp}.secret"), "a vault reference, `vault:<id>`"));
                            }
                        }
                    }
                }
            }
            Probe::Tcp(t) => {
                check_host(&t.host, t.allow_remote_host, &p, errs);

                if t.port == 0 {
                    errs.push(err(&format!("{p}.port"), "between 1 and 65535"));
                }
            }
            Probe::Exec(e) => {
                if e.argv.is_empty() || e.argv.len() > MAX_ARGS {
                    errs.push(err(&format!("{p}.argv"), format!("a program and up to {} arguments", MAX_ARGS - 1)));
                } else if e.argv[0].trim().is_empty() {
                    errs.push(err(&format!("{p}.argv"), "the program can't be empty"));
                }

                if e.argv.iter().any(|a| a.len() > 4096 || a.contains('\0')) {
                    errs.push(err(&format!("{p}.argv"), "arguments: at most 4096 bytes, no NUL"));
                }

                check_exit_codes(&e.expected_exit_codes, &p, errs);
            }
            Probe::Shell(s) => {
                if s.script.trim().is_empty() || s.script.len() > MAX_SCRIPT || s.script.contains('\0') {
                    errs.push(err(&format!("{p}.script"), format!("1 to {MAX_SCRIPT} bytes, no NUL")));
                }

                check_exit_codes(&s.expected_exit_codes, &p, errs);
            }
        }
    }
}
