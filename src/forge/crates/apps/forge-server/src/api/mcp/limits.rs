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

/// Per-connection rate and concurrency limits for `tools/call`.
#[derive(Debug, Default)]
pub struct McpLimits(Mutex<HashMap<String, Bucket>>);

impl McpLimits {
    /// Takes a slot; it is given back when the guard drops, also when the
    /// request is abandoned midway.
    pub(crate) fn acquire(&self, connection: &str) -> Result<Slot<'_>, &'static str> {
        self.take(connection)?;
        Ok(Slot { limits: self, connection: connection.to_owned() })
    }

    pub(crate) fn take(&self, connection: &str) -> Result<(), &'static str> {
        let Ok(mut m) = self.0.lock() else { return Err("busy") };
        if m.len() > 10_000 {
            m.retain(|_, b| b.in_flight > 0 || b.at.elapsed().as_secs() < 300);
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
        if let Ok(mut m) = self.0.lock()
            && let Some(b) = m.get_mut(connection)
        {
            b.in_flight = b.in_flight.saturating_sub(1);
        }
    }
}
