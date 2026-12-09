//! Login throttling: bounds online password guessing per account, per
//! client address and per account-and-address. The client address itself
//! comes from `forge-server`'s `client_addr`.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::once_per_window::OncePerWindow;

const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_FAILURES: u32 = 10;
const MAX_KEYS: usize = 100_000;
/// Failures from one address across all accounts (password spraying).
pub const MAX_PER_ADDRESS: u32 = 50;
/// Failures for one account from all addresses (distributed guessing). Far
/// above [`MAX_FAILURES`], so one attacker cannot lock the owner out.
pub const MAX_PER_ACCOUNT: u32 = 100;
/// Wrong device codes a signed-in person may enter in 15 minutes.
const MAX_WRONG_DEVICE_CODES: u32 = 10;

/// What a person's device-code lookup found.
#[derive(Debug, PartialEq, Eq)]
pub enum DeviceCodeLookup<T> {
    /// The code names a pending request.
    Found(T),
    /// No pending request has that code; the failure was counted.
    Unknown,
    /// Too many wrong codes; the lookup did not run.
    Throttled,
}

/// What a step-up authenticator code check found.
#[derive(Debug, PartialEq, Eq)]
pub enum StepUpCode {
    /// The code is right; the person's wrong-code count was cleared.
    Verified,
    /// The code is wrong or missing; the failure was counted.
    Wrong,
    /// Too many wrong codes; the code was not checked. `report` is true
    /// for the first refusal in the throttle's window, which is audited.
    Throttled { report: bool },
}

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
/// IPv6 /64 (`forge_core::client_address::client_key`; #39). A loopback address is almost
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
        let addr = forge_core::client_address::client_key(ip);
        keys.push(LoginLimit { key: format!("{login}|{addr}"), max: MAX_FAILURES, clear_on_success: true });
        keys.push(LoginLimit { key: format!("ip:{addr}"), max: MAX_PER_ADDRESS, clear_on_success: false });
    }

    keys
}

/// Failure counts per throttle key. The table holds at most `max_keys`
/// entries (#38).
#[derive(Debug)]
pub struct LoginThrottle {
    failures: Mutex<HashMap<String, (u32, Instant)>>,
    max_keys: usize,
    /// Step-up refusals already audited in this window.
    reported: OncePerWindow,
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
        Self { failures: Mutex::default(), max_keys: max_keys.max(1), reported: OncePerWindow::new(WINDOW) }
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

    /// Looks up a device code for `user`, counting wrong codes per person.
    pub fn device_code_lookup<T>(
        &self,
        user: forge_core::UserId,
        lookup: impl FnOnce() -> Option<T>,
    ) -> DeviceCodeLookup<T> {
        let key = format!("device:{user}");
        if !self.allowed_up_to(&key, MAX_WRONG_DEVICE_CODES) {
            return DeviceCodeLookup::Throttled;
        }

        match lookup() {
            Some(found) => DeviceCodeLookup::Found(found),
            None => {
                self.record_failure(&key);
                DeviceCodeLookup::Unknown
            }
        }
    }

    /// Checks a step-up code for `user` under the person's step-up throttle,
    /// shared by every session and every action that asks for a code.
    /// `verify` runs only when the throttle allows it. A refusal at `now` is
    /// marked for audit once per person and window.
    pub async fn step_up_code(
        &self,
        user: forge_core::UserId,
        now: forge_core::Timestamp,
        verify: impl Future<Output = bool>,
    ) -> StepUpCode {
        let key = format!("step-up:{user}");
        if !self.allowed(&key) {
            return StepUpCode::Throttled { report: self.reported.first(&key, now) };
        }

        // Allowed again: the next lockout is a new one and is reported.
        self.reported.forget(&key);

        if !verify.await {
            self.record_failure(&key);

            return StepUpCode::Wrong;
        }

        self.reset(&key);

        StepUpCode::Verified
    }

    pub fn reset(&self, key: &str) {
        if let Ok(mut map) = self.failures.lock() {
            map.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
