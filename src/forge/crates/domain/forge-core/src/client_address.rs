//! The key a client address is rate-limited by.

/// The key a client address is limited by: an IPv6 /64 (one host usually
/// owns a whole /64, so per-address keys would not limit it) or the IPv4
/// address.
#[must_use]
pub fn client_key(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v) => {
            let s = v.segments();
            std::net::IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv6_is_limited_per_64() {
        let a: std::net::IpAddr = "2001:db8:1:2::1".parse().unwrap_or_else(|e| panic!("{e}"));
        let b: std::net::IpAddr = "2001:db8:1:2:ffff::9".parse().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(client_key(a), client_key(b));
        let v4: std::net::IpAddr = "192.0.2.1".parse().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(client_key(v4), v4);
    }
}
