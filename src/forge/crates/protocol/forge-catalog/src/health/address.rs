//! Which hosts and addresses a probe may target.

use std::net::IpAddr;

use super::*;

/// Addresses no probe may target: link-local (cloud metadata lives there),
/// unspecified, multicast and broadcast.
#[must_use]
pub fn forbidden_address(ip: IpAddr) -> bool {
    match canonical(ip) {
        IpAddr::V4(v4) => v4.is_link_local() || v4.is_unspecified() || v4.is_multicast() || v4.is_broadcast(),
        IpAddr::V6(v6) => {
            let seg = v6.segments();

            // fe80::/10 link-local; fd00:ec2::254 is the AWS IPv6 metadata endpoint.
            (seg[0] & 0xffc0) == 0xfe80
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6 == std::net::Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254)
        }
    }
}

/// IPv6 prefixes whose addresses are delivered to an IPv4 destination the
/// address itself names, through a relay or translator outside Forge's
/// view: 6to4 (`2002::/16`), Teredo (`2001::/32`), local-use NAT64
/// (`64:ff9b:1::/48`) and IPv4-translated (`::ffff:0:0:0/96`).
/// `2002:a9fe:a9fe::1` is one way to write 169.254.169.254. A caller that
/// must not reach internal IPv4 addresses refuses these outright.
#[must_use]
pub fn transition_address(ip: IpAddr) -> bool {
    let IpAddr::V6(v6) = ip else { return false };
    let s = v6.segments();

    s[0] == 0x2002
        || (s[0] == 0x2001 && s[1] == 0)
        || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
        || (s[..4] == [0, 0, 0, 0] && s[4] == 0xffff && s[5] == 0)
}

/// The IPv4 address an IPv6 address stands for, if it embeds one:
/// IPv4-mapped (`::ffff:a.b.c.d`), IPv4-compatible (`::a.b.c.d`, not `::` or
/// `::1`) and NAT64 (`64:ff9b::/96`). Checks run on that IPv4 address, so
/// `::a9fe:a9fe` is refused like `169.254.169.254`.
#[must_use]
pub fn canonical(ip: IpAddr) -> IpAddr {
    let IpAddr::V6(v6) = ip else { return ip };

    if let Some(v4) = v6.to_ipv4_mapped() {
        return IpAddr::V4(v4);
    }

    let seg = v6.segments();
    let low =
        std::net::Ipv4Addr::new((seg[6] >> 8) as u8, (seg[6] & 0xff) as u8, (seg[7] >> 8) as u8, (seg[7] & 0xff) as u8);
    let compatible = seg[..6].iter().all(|s| *s == 0) && u32::from(low) > 1;
    let nat64 = seg[0] == 0x64 && seg[1] == 0xff9b && seg[2..6].iter().all(|s| *s == 0);
    if compatible || nat64 { IpAddr::V4(low) } else { ip }
}

/// A host that isn't an IP literal but whose last label is all digits or
/// hex (`0x…`): resolvers may read it as an encoded IPv4 address
/// (`2852039166`, `0xa9fea9fe`, `0251.0376.0251.0376` for 169.254.169.254).
#[must_use]
pub fn numeric_host(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return false;
    }

    let last = host.trim_end_matches('.').rsplit('.').next().unwrap_or_default().to_ascii_lowercase();

    !last.is_empty() && (last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x"))
}
/// Host names that resolve to metadata services.
#[must_use]
pub fn forbidden_name(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    ["metadata", "metadata.google.internal", "metadata.goog", "instance-data", "instance-data.ec2.internal"]
        .contains(&h.as_str())
}

pub(super) fn valid_host(host: &str) -> bool {
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }

    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        })
}

pub(super) fn check_host(host: &str, allow_remote: bool, at: &str, errs: &mut Vec<FieldError>) {
    if host.is_empty() {
        if allow_remote {
            errs.push(err(&format!("{at}.allow_remote_host"), "set a host, or turn this off to probe the workload"));
        }

        return;
    }

    if !valid_host(host) {
        errs.push(err(&format!("{at}.host"), "not a valid host name or IP address"));
        return;
    }

    if numeric_host(host) {
        errs.push(err(&format!("{at}.host"), "write an IP address in its normal form, or use a host name"));
        return;
    }

    let local = workload_host(host);

    if host.parse::<IpAddr>().is_ok_and(forbidden_address) {
        errs.push(err(&format!("{at}.host"), "link-local and metadata addresses can't be probed"));
        return;
    }

    // 6to4, Teredo and local-use NAT64 name an IPv4 destination a relay
    // delivers to: `2002:a9fe:a9fe::1` is 169.254.169.254.
    if host.parse::<IpAddr>().is_ok_and(transition_address) {
        errs.push(err(
            &format!("{at}.host"),
            "IPv6 transition addresses (6to4, Teredo, NAT64) can't be probed; use the IPv4 address",
        ));
        return;
    }

    if forbidden_name(host) {
        errs.push(err(&format!("{at}.host"), "metadata service names can't be probed"));
        return;
    }

    if !local && !allow_remote {
        errs.push(err(
            &format!("{at}.allow_remote_host"),
            "probing a host other than the workload must be allowed explicitly",
        ));
    }
}
