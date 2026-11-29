//! Login throttling: bounds online password guessing per account, per
//! client address and per account-and-address, and finds the client address
//! behind configured reverse proxies.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_FAILURES: u32 = 10;
const MAX_KEYS: usize = 100_000;
/// Failures from one address across all accounts (password spraying).
pub const MAX_PER_ADDRESS: u32 = 50;
/// Failures for one account from all addresses (distributed guessing). Far
/// above [`MAX_FAILURES`], so one attacker cannot lock the owner out.
pub const MAX_PER_ACCOUNT: u32 = 100;

/// One throttle key of a sign-in attempt with its limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginLimit {
    /// The key failures are counted under.
    pub key: String,
    /// Failures allowed per window.
    pub max: u32,
    /// Whether a successful sign-in clears the count. The address-wide count
    /// stays: one success does not clear spraying.
    pub clear_on_success: bool,
}

/// Throttle keys for one sign-in attempt, each with its limit: account,
/// account and address, and address. An address is an IPv4 address or an
/// IPv6 /64 (`rate_limit::client_key`; #39). A loopback address is almost
/// always a reverse proxy on the same host that is not in `trusted_proxies`:
/// every client would share it, so it gets neither address limit. The
/// address-wide one would let anyone block sign-in for everyone, and the
/// account-and-address one would let ten wrong passwords from anyone lock
/// the owner out (#37). The account limit still applies.
#[must_use]
pub fn login_keys(login: &str, ip: IpAddr) -> Vec<LoginLimit> {
    let ip = ip.to_canonical();
    let mut keys = vec![LoginLimit { key: format!("account:{login}"), max: MAX_PER_ACCOUNT, clear_on_success: true }];

    if !ip.is_loopback() {
        let addr = crate::rate_limit::client_key(ip);
        keys.push(LoginLimit { key: format!("{login}|{addr}"), max: MAX_FAILURES, clear_on_success: true });
        keys.push(LoginLimit { key: format!("ip:{addr}"), max: MAX_PER_ADDRESS, clear_on_success: false });
    }

    keys
}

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

/// Failure counts per throttle key. The table holds at most `max_keys`
/// entries (#38).
#[derive(Debug)]
pub struct LoginThrottle {
    failures: Mutex<HashMap<String, (u32, Instant)>>,
    max_keys: usize,
}

impl Default for LoginThrottle {
    fn default() -> Self {
        Self::with_max_keys(MAX_KEYS)
    }
}

impl LoginThrottle {
    /// A throttle whose table holds at most `max_keys` entries.
    #[must_use]
    pub fn with_max_keys(max_keys: usize) -> Self {
        Self { failures: Mutex::default(), max_keys: max_keys.max(1) }
    }

    /// Whether another attempt for `key` is allowed now.
    pub fn allowed(&self, key: &str) -> bool {
        self.allowed_up_to(key, MAX_FAILURES)
    }

    /// Whether another attempt for `key` is allowed with a limit of `max`
    /// failures per window.
    pub fn allowed_up_to(&self, key: &str, max: u32) -> bool {
        let Ok(map) = self.failures.lock() else { return false };
        map.get(key).is_none_or(|(n, since)| *n < max || since.elapsed() > WINDOW)
    }

    /// Counts one failure for `key`.
    pub fn record_failure(&self, key: &str) {
        let Ok(mut map) = self.failures.lock() else { return };
        if map.len() >= self.max_keys && !map.contains_key(key) {
            Self::make_room(&mut map);
        }

        let e = map.entry(key.to_owned()).or_insert((0, Instant::now()));
        if e.1.elapsed() > WINDOW {
            *e = (0, Instant::now());
        }

        e.0 += 1;
    }

    /// Frees space in a full table: expired entries first, and if none
    /// expired, the tenth with the fewest failures (oldest first among
    /// equals). A flood of new keys so pushes out its own single-failure
    /// entries before any count that is near or over a limit.
    fn make_room(map: &mut HashMap<String, (u32, Instant)>) {
        let before = map.len();
        map.retain(|_, (_, since)| since.elapsed() <= WINDOW);

        if map.len() < before {
            return;
        }

        let mut counts: Vec<(u32, Instant)> = map.values().copied().collect();
        let nth = counts.len() / 10;
        let (_, cutoff, _) = counts.select_nth_unstable(nth);
        let cutoff = *cutoff;
        map.retain(|_, v| *v > cutoff);
    }

    pub fn reset(&self, key: &str) {
        if let Ok(mut map) = self.failures.lock() {
            map.remove(key);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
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

    /// One address cannot lock an account for everyone, and spraying from
    /// one address is limited across accounts.
    #[test]
    fn limits_per_account_address_and_both() {
        let t = LoginThrottle::default();
        let a: IpAddr = "198.51.100.7".parse().unwrap();
        let b: IpAddr = "203.0.113.9".parse().unwrap();

        for _ in 0..MAX_FAILURES {
            for l in login_keys("admin", a) {
                t.record_failure(&l.key);
            }
        }

        let ok = |login: &str, ip| login_keys(login, ip).iter().all(|l| t.allowed_up_to(&l.key, l.max));
        assert!(!ok("admin", a), "the attacker's address is stopped for this account");
        assert!(ok("admin", b), "the owner can still sign in from elsewhere");

        for i in 0..MAX_PER_ADDRESS {
            for l in login_keys(&format!("user{i}"), a) {
                t.record_failure(&l.key);
            }
        }

        assert!(!ok("someone-else", a), "spraying from one address is stopped");
    }

    /// #37: behind a local proxy that is not in `trusted_proxies` every
    /// client is 127.0.0.1, so no limit is keyed by that address: ten wrong
    /// passwords from a stranger must not lock the owner out.
    #[test]
    fn a_shared_loopback_address_gets_no_address_limits() {
        for local in ["127.0.0.1", "::1", "::ffff:127.0.0.1"] {
            let local: IpAddr = local.parse().unwrap();
            let keys = login_keys("admin", local);
            assert_eq!(keys.len(), 1, "{local}: only the account limit");
            assert_eq!((keys[0].key.as_str(), keys[0].max), ("account:admin", MAX_PER_ACCOUNT));

            let t = LoginThrottle::default();

            for _ in 0..MAX_FAILURES {
                for l in &keys {
                    t.record_failure(&l.key);
                }
            }

            assert!(keys.iter().all(|l| t.allowed_up_to(&l.key, l.max)), "{local}: the owner is not locked out");
        }
    }

    /// #39: one host usually owns a whole IPv6 /64, so its addresses share
    /// the address limits.
    #[test]
    fn ipv6_addresses_in_one_64_share_the_address_limits() {
        let a: IpAddr = "2001:db8:1:2::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:ffff:ffff:ffff:9".parse().unwrap();
        let other: IpAddr = "2001:db8:1:3::1".parse().unwrap();
        assert_eq!(login_keys("admin", a), login_keys("admin", b));
        assert_ne!(login_keys("admin", a), login_keys("admin", other));

        let mapped: IpAddr = "::ffff:198.51.100.7".parse().unwrap();
        let v4: IpAddr = "198.51.100.7".parse().unwrap();
        assert_eq!(login_keys("admin", mapped), login_keys("admin", v4), "an IPv4-mapped address is its IPv4 address");

        let t = LoginThrottle::default();

        for i in 0..MAX_PER_ADDRESS {
            let ip: IpAddr = format!("2001:db8:1:2::{i:x}").parse().unwrap();

            for l in login_keys(&format!("user{i}"), ip) {
                t.record_failure(&l.key);
            }
        }

        assert!(!login_keys("someone-else", b).iter().all(|l| t.allowed_up_to(&l.key, l.max)), "spraying is stopped");
        assert!(login_keys("someone-else", other).iter().all(|l| t.allowed_up_to(&l.key, l.max)));
    }

    /// #38: a flood of fresh keys cannot grow the table past its bound, and
    /// it pushes out its own entries, not a count that reached a limit.
    #[test]
    fn the_table_is_bounded_and_keeps_the_highest_counts() {
        let t = LoginThrottle::with_max_keys(100);

        for _ in 0..MAX_FAILURES {
            t.record_failure("locked");
        }

        for i in 0..10_000 {
            t.record_failure(&format!("noise{i}"));
        }

        assert!(t.failures.lock().unwrap().len() <= 100);
        assert!(!t.allowed("locked"), "the locked key survived the flood");

        // A key already in the table is counted without evicting anything.
        let before = t.failures.lock().unwrap().len();
        t.record_failure("locked");
        assert_eq!(t.failures.lock().unwrap().len(), before);
    }

    #[test]
    fn locks_after_max_failures() {
        let t = LoginThrottle::default();

        for _ in 0..MAX_FAILURES {
            assert!(t.allowed("a"));
            t.record_failure("a");
        }

        assert!(!t.allowed("a"));
        assert!(t.allowed("b"));
        t.reset("a");
        assert!(t.allowed("a"));
    }
}
