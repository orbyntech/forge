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
/// Tool calls running at once in this process, all connections together.
/// Each connection may run [`MAX_IN_FLIGHT`]; this stops many connections
/// from tying up every worker (D-364). Limits are per process, not shared
/// between Forge servers.
pub(crate) const MAX_TOTAL_IN_FLIGHT: usize = 256;

/// How often one caller may start a call, and how many it may run at once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rate {
    pub per_minute: f64,
    pub burst: f64,
    pub in_flight: u32,
}

/// Tool calls of one connection.
const CALLS: Rate = Rate { per_minute: CALLS_PER_MINUTE, burst: BURST, in_flight: MAX_IN_FLIGHT };
/// Reads of connectors' metadata documents for one person: each is an
/// outbound request that can take seconds, and a sign-in needs one or two.
const METADATA_FETCHES: Rate = Rate { per_minute: 10.0, burst: 10.0, in_flight: 2 };
/// Metadata documents read at once in this process.
const MAX_METADATA_FETCHES: usize = 16;

/// Per-connection rate and concurrency limits for `tools/call`. Elapsed
/// time is monotonic (`Instant`): refill rates are not domain time, so the
/// `Clock` port does not apply.
#[derive(Debug)]
pub struct McpLimits {
    table: Mutex<Table>,
    rate: Rate,
    cap: usize,
    /// Tool calls running at once across every connection.
    total_cap: usize,
}

#[derive(Debug, Default)]
struct Table {
    buckets: HashMap<String, Bucket>,
    in_flight: usize,
}

impl Default for McpLimits {
    fn default() -> Self {
        Self::with_caps(MAX_BUCKETS, MAX_TOTAL_IN_FLIGHT)
    }
}

impl McpLimits {
    pub(crate) fn with_caps(cap: usize, total_cap: usize) -> Self {
        Self { table: Mutex::new(Table::default()), rate: CALLS, cap, total_cap }
    }

    /// Limits on reading metadata documents, per person (D-363).
    pub(crate) fn for_metadata_fetches() -> Self {
        Self { rate: METADATA_FETCHES, ..Self::with_caps(MAX_BUCKETS, MAX_METADATA_FETCHES) }
    }

    /// Takes a slot; it is given back when the guard drops, also when the
    /// request is abandoned midway.
    pub(crate) fn acquire(&self, connection: &str) -> Result<Slot<'_>, &'static str> {
        self.take(connection)?;
        Ok(Slot { limits: self, connection: connection.to_owned() })
    }

    pub(crate) fn take(&self, connection: &str) -> Result<(), &'static str> {
        let Ok(mut guard) = self.table.lock() else { return Err("busy") };
        let table = &mut *guard;

        // Server-wide bound, checked before any per-connection state changes.
        if table.in_flight >= self.total_cap {
            return Err("the server is busy; try again shortly");
        }

        let m = &mut table.buckets;

        if !m.contains_key(connection) && m.len() >= self.cap {
            m.retain(|_, b| b.in_flight > 0 || b.at.elapsed().as_secs() < IDLE_SECS);

            if m.len() >= self.cap {
                return Err("the server is busy; try again shortly");
            }
        }

        let b = m.entry(connection.to_owned()).or_insert(Bucket {
            tokens: self.rate.burst,
            at: Instant::now(),
            in_flight: 0,
        });
        let now = Instant::now();
        b.tokens =
            (b.tokens + now.duration_since(b.at).as_secs_f64() * self.rate.per_minute / 60.0).min(self.rate.burst);
        b.at = now;

        if b.in_flight >= self.rate.in_flight {
            return Err("too many tool calls at once for this connection");
        }

        if b.tokens < 1.0 {
            return Err("too many tool calls; wait a moment");
        }

        b.tokens -= 1.0;
        b.in_flight += 1;
        table.in_flight += 1;

        Ok(())
    }

    pub(crate) fn release(&self, connection: &str) {
        let Ok(mut guard) = self.table.lock() else { return };
        let table = &mut *guard;

        if let Some(b) = table.buckets.get_mut(connection)
            && b.in_flight > 0
        {
            b.in_flight -= 1;
            table.in_flight = table.in_flight.saturating_sub(1);
        }
    }
}
