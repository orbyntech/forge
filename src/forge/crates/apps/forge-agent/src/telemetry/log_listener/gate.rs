//! Listener limits, the ingest keys and the per-key rate gate.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use forge_proto::messages::{IngestKey, ListenerTuning};

const MIB: u64 = 1024 * 1024;
/// Connections served at once over every address.
pub(super) const MAX_CONNECTIONS: usize = 256;
/// Most rate buckets kept (one per key).
const MAX_BUCKETS: usize = forge_proto::messages::MAX_INGEST_KEYS;
pub(super) const HEADER_TIMEOUT: Duration = Duration::from_secs(10);

/// Listener limits; `0` in [`ListenerTuning`] keeps a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_body_bytes: u64,
    /// Requests per second per key (burst twice that).
    pub rate_per_sec: u32,
    pub rate_on_loopback: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_body_bytes: MIB, rate_per_sec: 50, rate_on_loopback: false }
    }
}

impl Limits {
    #[must_use]
    pub fn from_tuning(t: &ListenerTuning) -> Self {
        let d = Self::default();
        Self {
            max_body_bytes: if t.max_body_bytes == 0 {
                d.max_body_bytes
            } else {
                t.max_body_bytes.clamp(1024, 16 * MIB)
            },
            rate_per_sec: if t.rate_per_sec == 0 { d.rate_per_sec } else { t.rate_per_sec.min(100_000) },
            rate_on_loopback: t.rate_on_loopback,
        }
    }
}

/// A token bucket.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    at: Instant,
}

/// The keys and limits the listener checks, updated from heartbeats.
#[derive(Debug, Default)]
pub struct Gate {
    keys: RwLock<Vec<[u8; 32]>>,
    limits: RwLock<Limits>,
    buckets: Mutex<HashMap<[u8; 32], Bucket>>,
}

/// Why a request is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Unauthorized,
    RateLimited,
}

impl Gate {
    /// Replaces the accepted keys (hashes of 32 bytes; others are ignored).
    pub fn set_keys(&self, keys: &[IngestKey]) {
        let v: Vec<[u8; 32]> = keys
            .iter()
            .take(forge_proto::messages::MAX_INGEST_KEYS)
            .filter_map(|k| <[u8; 32]>::try_from(k.hash.as_slice()).ok())
            .collect();

        // Buckets of keys that are gone are forgotten.
        self.buckets.lock().unwrap_or_else(PoisonError::into_inner).retain(|h, _| v.contains(h));
        *self.keys.write().unwrap_or_else(PoisonError::into_inner) = v;
    }

    pub fn set_limits(&self, l: Limits) {
        *self.limits.write().unwrap_or_else(PoisonError::into_inner) = l;
    }

    #[must_use]
    pub fn limits(&self) -> Limits {
        *self.limits.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The key's hash when it is accepted here. Every stored hash is
    /// compared, in constant time.
    #[must_use]
    pub fn check_key(&self, key: &str) -> Option<[u8; 32]> {
        let h = forge_secrets::crypto::sha256(key.as_bytes());
        let keys = self.keys.read().unwrap_or_else(PoisonError::into_inner);
        let mut found = false;

        for k in keys.iter() {
            found |= forge_secrets::crypto::constant_time_eq(k, &h);
        }

        found.then_some(h)
    }

    /// Takes one token of `key`'s bucket.
    fn take(&self, key: [u8; 32], rate: u32, now: Instant) -> bool {
        let rate = f64::from(rate.max(1));
        let burst = rate * 2.0;
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        if !buckets.contains_key(&key) && buckets.len() >= MAX_BUCKETS {
            buckets.clear();
        }

        let b = buckets.entry(key).or_insert(Bucket { tokens: burst, at: now });
        b.tokens = (b.tokens + now.duration_since(b.at).as_secs_f64() * rate).min(burst);
        b.at = now;

        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    /// Checks a request's key and, where it applies, its rate.
    pub fn admit(&self, key: Option<&str>, local: IpAddr, now: Instant) -> Result<[u8; 32], Refusal> {
        let hash = key.and_then(|k| self.check_key(k)).ok_or(Refusal::Unauthorized)?;
        let l = self.limits();
        if (!local.is_loopback() || l.rate_on_loopback) && !self.take(hash, l.rate_per_sec, now) {
            return Err(Refusal::RateLimited);
        }

        Ok(hash)
    }
}
