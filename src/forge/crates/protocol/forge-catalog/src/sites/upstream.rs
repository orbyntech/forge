//! Upstream addresses, routes and proxy options.

use std::collections::BTreeMap;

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

/// Whether a certificate for `cert_domains` covers `name` (exact, or a
/// wildcard for one label).
#[must_use]
pub fn covers(cert_domains: &[String], name: &str) -> bool {
    let name = name.to_ascii_lowercase();

    cert_domains.iter().any(|d| {
        d == &name
            || d.strip_prefix("*.").is_some_and(|base| name.split_once('.').is_some_and(|(_, rest)| rest == base))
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

/// The weight of an upstream that has none of its own.
const DEFAULT_WEIGHT: u32 = 100;

/// Why the upstreams of a rule cannot be balanced as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BalanceError {
    /// A weight for an address that is not an active upstream.
    NotActive { upstream: String },
    /// A weight outside 1–1000.
    OutOfRange { upstream: String },
    /// Nginx refuses `backup` servers with `ip_hash`.
    IpHashStandby,
}

impl std::fmt::Display for BalanceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotActive { upstream } => write!(f, "weight for `{upstream}`, which is not an active upstream"),
            Self::OutOfRange { upstream } => write!(f, "the weight of `{upstream}` must be 1–1000"),
            Self::IpHashStandby => f.write_str(
                "IP hash balancing cannot be used with standby targets (Nginx refuses it): choose round robin or \
                 least connections, or remove the standby targets",
            ),
        }
    }
}

impl std::error::Error for BalanceError {}

/// The site checks report plain messages.
impl From<BalanceError> for String {
    fn from(e: BalanceError) -> Self {
        e.to_string()
    }
}

/// Checks that weights belong to active upstreams and are in range.
pub(crate) fn check_weights(weights: &BTreeMap<String, u32>, upstreams: &[String]) -> Result<(), BalanceError> {
    for (u, w) in weights {
        if !upstreams.contains(u) {
            return Err(BalanceError::NotActive { upstream: u.clone() });
        }

        if !(1..=1000).contains(w) {
            return Err(BalanceError::OutOfRange { upstream: u.clone() });
        }
    }

    Ok(())
}

/// Checks that Nginx can use `balance` with these standby upstreams.
pub(crate) fn check_standby(balance: Balance, standby: &[String]) -> Result<(), BalanceError> {
    if balance == Balance::IpHash && !standby.is_empty() {
        return Err(BalanceError::IpHashStandby);
    }

    Ok(())
}

/// `upstream` block body lines for active and standby servers. Weights are
/// written on every active server as soon as one is not the default: Nginx
/// counts a server without a weight as 1, not as 100.
pub(crate) fn upstream_block(
    name: &str,
    upstreams: &[String],
    standby: &[String],
    weights: &BTreeMap<String, u32>,
    balance: Balance,
) -> String {
    let mut servers = String::new();
    let weight_of = |u: &String| weights.get(u).copied().unwrap_or(DEFAULT_WEIGHT);
    let weighted = upstreams.iter().any(|u| weight_of(u) != DEFAULT_WEIGHT);

    for u in upstreams {
        let weight = if weighted { format!(" weight={}", weight_of(u)) } else { String::new() };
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
    pub(crate) access: Option<&'a PathAccess>,
    pub(crate) limit: Option<Limit>,
}

/// The rate limit of one `location`.
pub(crate) struct Limit {
    pub(crate) zone: String,
    pub(crate) burst: u32,
}

impl Limit {
    /// `None` for a rate of 0: unlimited.
    pub(crate) fn new(zone: String, rate: u32, burst: u32) -> Option<Self> {
        (rate > 0).then(|| Self { zone, burst: if burst > 0 { burst } else { rate.saturating_mul(2) } })
    }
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
