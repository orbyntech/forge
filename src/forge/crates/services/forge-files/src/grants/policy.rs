//! Pure rules: what a grant change narrows or widens, and IP allow-lists.

use std::net::IpAddr;

use forge_core::files::FileGrant;
use serde_json::json;

/// Fields that changed, as `{field: {before, after}}`. The token hash and
/// usage counters are never included.
#[must_use]
pub fn grant_diff(before: &FileGrant, after: &FileGrant) -> serde_json::Map<String, serde_json::Value> {
    let (b, a) = (json!(before), json!(after));
    let mut out = serde_json::Map::new();

    for key in [
        "name",
        "roots",
        "write",
        "delete",
        "expires_at",
        "allowed_ips",
        "max_sessions",
        "bandwidth_kbps",
        "transfer_limit",
        "owner",
    ] {
        if b[key] != a[key] {
            out.insert(key.to_owned(), json!({ "before": b[key], "after": a[key] }));
        }
    }

    out
}

/// Whether `after` takes anything away that open sessions may be using:
/// a folder, an operation, a client address, a session, bandwidth or
/// transfer allowance, or lifetime.
#[must_use]
pub fn narrows(before: &FileGrant, after: &FileGrant) -> bool {
    let tighter = |b: Option<u64>, a: Option<u64>| match (b, a) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(b), Some(a)) => a < b,
    };

    before.roots.iter().any(|r| !after.roots.contains(r))
        || (before.write && !after.write)
        || (before.delete && !after.delete)
        || before.allowed_ips != after.allowed_ips
        || after.max_sessions < before.max_sessions
        || tighter(before.bandwidth_kbps.map(u64::from), after.bandwidth_kbps.map(u64::from))
        || tighter(before.transfer_limit, after.transfer_limit)
        || after.expires_at.0 < before.expires_at.0
}

/// Whether `after` gives anything `before` did not: a folder, upload or delete.
#[must_use]
pub fn widens(before: &FileGrant, after: &FileGrant) -> bool {
    after.roots.iter().any(|r| !before.roots.contains(r))
        || (after.write && !before.write)
        || (after.delete && !before.delete)
}

/// Whether `ip` matches an entry of `list` (addresses or CIDR ranges).
#[must_use]
pub fn ip_allowed(list: &[String], ip: Option<IpAddr>) -> bool {
    if list.is_empty() {
        return true;
    }

    let Some(ip) = ip else { return false };

    list.iter().any(|entry| match entry.split_once('/') {
        None => entry.parse::<IpAddr>().is_ok_and(|a| a == ip),
        Some((net, bits)) => match (net.parse::<IpAddr>(), bits.parse::<u32>(), ip) {
            (Ok(IpAddr::V4(n)), Ok(b), IpAddr::V4(a)) if b <= 32 => {
                let mask = if b == 0 { 0 } else { u32::MAX << (32 - b) };
                u32::from(n) & mask == u32::from(a) & mask
            }
            (Ok(IpAddr::V6(n)), Ok(b), IpAddr::V6(a)) if b <= 128 => {
                let mask = if b == 0 { 0 } else { u128::MAX << (128 - b) };
                u128::from(n) & mask == u128::from(a) & mask
            }
            _ => false,
        },
    })
}

pub(crate) fn valid_ip_entry(e: &str) -> bool {
    match e.split_once('/') {
        None => e.parse::<IpAddr>().is_ok(),
        Some((n, b)) => match (n.parse::<IpAddr>(), b.parse::<u32>()) {
            (Ok(IpAddr::V4(_)), Ok(b)) => b <= 32,
            (Ok(IpAddr::V6(_)), Ok(b)) => b <= 128,
            _ => false,
        },
    }
}
