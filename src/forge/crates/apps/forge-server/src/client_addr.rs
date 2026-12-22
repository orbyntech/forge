//! The client address behind configured reverse proxies, and whether the
//! browser reached them over HTTPS (`[security] trusted_proxies`).

use std::net::{IpAddr, SocketAddr};

use axum::http::HeaderMap;

/// An IP address or CIDR from `[security] trusted_proxies`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrustedNet {
    addr: IpAddr,
    prefix: u8,
}

impl std::str::FromStr for TrustedNet {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        let (ip, prefix) = s.split_once('/').map_or((s, None), |(a, p)| (a, Some(p)));
        let addr: IpAddr = ip.parse().map_err(|_| format!("`{s}` is not an IP address or CIDR"))?;
        let max = if addr.is_ipv4() { 32 } else { 128 };

        let prefix = match prefix {
            None => max,
            Some(p) => p.parse::<u8>().ok().filter(|p| *p <= max).ok_or_else(|| format!("`{s}`: bad prefix length"))?,
        };

        Ok(Self { addr, prefix })
    }
}

impl TrustedNet {
    /// The prefix length (`0` covers every address).
    #[must_use]
    pub const fn prefix(&self) -> u8 {
        self.prefix
    }

    pub(crate) fn contains(&self, ip: IpAddr) -> bool {
        let bits = |ip: IpAddr| -> (u128, u8) {
            match ip {
                IpAddr::V4(v) => (u128::from(u32::from(v)), 32),
                IpAddr::V6(v) => match v.to_ipv4_mapped() {
                    Some(v4) => (u128::from(u32::from(v4)), 32),
                    None => (u128::from(v), 128),
                },
            }
        };
        let ((net, w1), (ip, w2)) = (bits(self.addr), bits(ip));
        if w1 != w2 {
            return false;
        }

        let shift = u32::from(w1 - self.prefix.min(w1));

        shift >= 128 || (net >> shift) == (ip >> shift)
    }
}

/// The client address: the TCP peer, unless the peer is a trusted proxy, in
/// which case the rightmost `X-Forwarded-For` entry that is not itself a
/// trusted proxy. Without trusted proxies the header is ignored (it can be
/// forged by anyone).
#[must_use]
pub fn client_ip(headers: &HeaderMap, peer: SocketAddr, trusted: &[TrustedNet]) -> IpAddr {
    let peer = peer.ip();
    let is_trusted = |ip: IpAddr| trusted.iter().any(|t| t.contains(ip));
    if !is_trusted(peer) {
        return peer;
    }

    let chain: Vec<IpAddr> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|p| p.trim().parse::<IpAddr>().ok())
        .collect();

    chain.into_iter().rev().find(|ip| !is_trusted(*ip)).unwrap_or(peer)
}

/// Whether the browser reached a trusted proxy over HTTPS: the TCP peer is
/// in `trusted` and its last `X-Forwarded-Proto` value is `https`. From any
/// other peer the header is ignored (anyone can send it).
#[must_use]
pub fn forwarded_https(headers: &HeaderMap, peer: SocketAddr, trusted: &[TrustedNet]) -> bool {
    if !trusted.iter().any(|t| t.contains(peer.ip())) {
        return false;
    }

    headers
        .get_all("x-forwarded-proto")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .next_back()
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
}

/// Whether a request came through a proxy on this machine that Forge does
/// not trust: the TCP peer is loopback, the request carries
/// `X-Forwarded-For` or `X-Forwarded-Proto`, and no proxy is trusted. Then
/// every client looks like `127.0.0.1` and HTTPS is not seen; adding
/// `127.0.0.1` to `[security] trusted_proxies` fixes both.
#[must_use]
pub fn untrusted_local_proxy(headers: &HeaderMap, peer: SocketAddr, trusted: &[TrustedNet]) -> bool {
    let peer = peer.ip().to_canonical();

    trusted.is_empty()
        && peer.is_loopback()
        && (headers.contains_key("x-forwarded-for") || headers.contains_key("x-forwarded-proto"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(ip: &str) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), 4000)
    }

    fn xff(v: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", v.parse().unwrap());

        h
    }

    /// Security review: the header is trusted only from configured proxies,
    /// and the rightmost untrusted hop is the client.
    #[test]
    fn client_address_trusts_only_configured_proxies() {
        let trusted: Vec<TrustedNet> = ["127.0.0.1", "10.0.0.0/8"].iter().map(|s| s.parse().unwrap()).collect();
        let forged = xff("203.0.113.9");
        assert_eq!(client_ip(&forged, peer("198.51.100.7"), &trusted).to_string(), "198.51.100.7", "direct client");
        assert_eq!(client_ip(&forged, peer("198.51.100.7"), &[]).to_string(), "198.51.100.7", "no proxies configured");
        assert_eq!(client_ip(&forged, peer("127.0.0.1"), &trusted).to_string(), "203.0.113.9", "behind the proxy");
        let spoofed = xff("1.2.3.4, 203.0.113.9, 10.1.2.3");
        assert_eq!(
            client_ip(&spoofed, peer("10.0.0.1"), &trusted).to_string(),
            "203.0.113.9",
            "entries left of the last untrusted hop are the client's own claims"
        );
        assert_eq!(client_ip(&HeaderMap::new(), peer("127.0.0.1"), &trusted).to_string(), "127.0.0.1");
        assert_eq!(client_ip(&xff("garbage"), peer("::ffff:127.0.0.1"), &trusted).to_string(), "::ffff:127.0.0.1");
        assert!("10.0.0.0/33".parse::<TrustedNet>().is_err() && "nope".parse::<TrustedNet>().is_err());
        assert!("2001:db8::/32".parse::<TrustedNet>().unwrap().contains("2001:db8::1".parse().unwrap()));
        assert!("0.0.0.0/0".parse::<TrustedNet>().unwrap().contains("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn a_local_proxy_that_is_not_trusted_is_noticed() {
        let mut proto = HeaderMap::new();
        proto.insert("x-forwarded-proto", "https".parse().unwrap());
        assert!(untrusted_local_proxy(&xff("203.0.113.9"), peer("127.0.0.1"), &[]));
        assert!(untrusted_local_proxy(&proto, peer("::1"), &[]));
        assert!(untrusted_local_proxy(&proto, peer("::ffff:127.0.0.1"), &[]));
        assert!(!untrusted_local_proxy(&HeaderMap::new(), peer("127.0.0.1"), &[]), "no proxy headers");
        assert!(!untrusted_local_proxy(&proto, peer("198.51.100.7"), &[]), "a remote client can send anything");
        let trusted: Vec<TrustedNet> = vec!["127.0.0.1".parse().unwrap()];
        assert!(!untrusted_local_proxy(&proto, peer("127.0.0.1"), &trusted), "already trusted");
    }
}
