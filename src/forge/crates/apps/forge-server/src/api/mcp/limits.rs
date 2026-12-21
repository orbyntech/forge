//! Per-connection call rate and concurrency limits.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use super::*;

// ------------------------------------------------------------ limits

#[derive(Debug)]
pub(crate) struct Bucket {
    pub(crate) tokens: f64,
    pub(crate) at: Instant,
    pub(crate) in_flight: u32,
}

/// One running tool call of a connection.
pub(crate) struct Slot<'a> {
    pub(crate) limits: &'a McpLimits,
    pub(crate) connection: String,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.limits.release(&self.connection);
    }
}

/// Connections tracked at most. Idle ones (no call running, none for
/// [`IDLE_SECS`]) are dropped to make room; when every entry is still in
/// use a new connection is turned away rather than evicting a live limit.
const MAX_BUCKETS: usize = 10_000;
const IDLE_SECS: u64 = 300;

/// Per-connection rate and concurrency limits for `tools/call`. Elapsed
/// time is monotonic (`Instant`): refill rates are not domain time, so the
/// `Clock` port does not apply.
#[derive(Debug)]
pub struct McpLimits {
    buckets: Mutex<HashMap<String, Bucket>>,
    cap: usize,
}

impl Default for McpLimits {
    fn default() -> Self {
        Self::with_cap(MAX_BUCKETS)
    }
}

impl McpLimits {
    pub(crate) fn with_cap(cap: usize) -> Self {
        Self { buckets: Mutex::new(HashMap::new()), cap }
    }

    /// Takes a slot; it is given back when the guard drops, also when the
    /// request is abandoned midway.
    pub(crate) fn acquire(&self, connection: &str) -> Result<Slot<'_>, &'static str> {
        self.take(connection)?;
        Ok(Slot { limits: self, connection: connection.to_owned() })
    }

    pub(crate) fn take(&self, connection: &str) -> Result<(), &'static str> {
        let Ok(mut m) = self.buckets.lock() else { return Err("busy") };

        if !m.contains_key(connection) && m.len() >= self.cap {
            m.retain(|_, b| b.in_flight > 0 || b.at.elapsed().as_secs() < IDLE_SECS);

            if m.len() >= self.cap {
                return Err("the server is busy; try again shortly");
            }
        }

        let b = m.entry(connection.to_owned()).or_insert(Bucket { tokens: BURST, at: Instant::now(), in_flight: 0 });
        let now = Instant::now();
        b.tokens = (b.tokens + now.duration_since(b.at).as_secs_f64() * CALLS_PER_MINUTE / 60.0).min(BURST);
        b.at = now;

        if b.in_flight >= MAX_IN_FLIGHT {
            return Err("too many tool calls at once for this connection");
        }

        if b.tokens < 1.0 {
            return Err("too many tool calls; wait a moment");
        }

        b.tokens -= 1.0;
        b.in_flight += 1;

        Ok(())
    }

    pub(crate) fn release(&self, connection: &str) {
        if let Ok(mut m) = self.buckets.lock()
            && let Some(b) = m.get_mut(connection)
        {
            b.in_flight = b.in_flight.saturating_sub(1);
        }
    }
}
