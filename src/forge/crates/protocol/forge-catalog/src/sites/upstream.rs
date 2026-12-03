//! Upstream addresses, routes and proxy options.

use super::*;

pub(crate) fn valid_domain(d: &str) -> bool {
    let d = d.strip_prefix("*.").unwrap_or(d);
    !d.is_empty()
        && d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

pub(crate) fn valid_upstream(u: &str) -> bool {
    let Some((host, port)) = u.rsplit_once(':') else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']');

    port.parse::<u16>().is_ok_and(|p| p > 0)
        && !host.is_empty()
        && host.len() <= 253
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
}

/// `upstream` block body lines for active and standby servers.
pub(crate) fn upstream_block(
    name: &str,
    upstreams: &[String],
    standby: &[String],
    weights: &std::collections::BTreeMap<String, u32>,
    balance: Balance,
) -> String {
    let mut servers = String::new();

    for u in upstreams {
        let weight = weights.get(u).filter(|w| **w != 100).map(|w| format!(" weight={w}")).unwrap_or_default();
        servers.push_str(&format!("    server {u}{weight} max_fails=3 fail_timeout=10s;\n"));
    }

    for u in standby {
        servers.push_str(&format!("    server {u} backup;\n"));
    }

    let balance = match balance {
        Balance::RoundRobin => "",
        Balance::LeastConn => "    least_conn;\n",
        Balance::IpHash => "    ip_hash;\n",
    };

    format!("upstream {name} {{\n{balance}{servers}    keepalive 16;\n}}\n\n")
}

/// What one `location` does (the default rule's or a path rule's).
pub(crate) struct Route<'a> {
    pub(crate) open: String,
    pub(crate) kind: RuleKind,
    pub(crate) upstream: String,
    pub(crate) proxy: &'a ProxyOptions,
    pub(crate) websockets: bool,
    pub(crate) redirect: Option<&'a RedirectTo>,
    pub(crate) static_root: Option<&'a StaticRoot>,
}

impl ProxyOptions {
    /// The default rule cannot strip a prefix (it has none).
    pub(crate) fn validate_default(&self) -> Result<(), String> {
        if self.strip_prefix {
            return Err("the default rule has no prefix to strip".into());
        }

        self.validate()
    }
}
