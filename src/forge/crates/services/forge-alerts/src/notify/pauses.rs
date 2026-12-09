//! Channel pauses after timeouts, and the report of a dispatch pass.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::{ChannelId, Timestamp};

use super::*;

/// Timeouts in a row per channel, and until when a channel is left alone.
/// Kept in memory on purpose: it only spares a hung receiver's time, and a
/// restart that forgets it costs one more timeout.
#[derive(Debug, Clone, Default)]
pub struct ChannelPauses(Arc<std::sync::Mutex<HashMap<ChannelId, (u32, Timestamp)>>>);

impl ChannelPauses {
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<ChannelId, (u32, Timestamp)>> {
        // The map holds counters only; a panic elsewhere leaves it usable.
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn paused(&self, channel: ChannelId, now: Timestamp) -> bool {
        self.lock().get(&channel).is_some_and(|(_, until)| now < *until)
    }

    /// Counts a timeout; pauses the channel when `limit` came in a row.
    pub(crate) fn timed_out(&self, channel: ChannelId, limit: u32, until: Timestamp) {
        let mut map = self.lock();
        let entry = map.entry(channel).or_insert((0, Timestamp(0)));
        entry.0 += 1;

        if entry.0 >= limit.max(1) {
            *entry = (0, until);
        }
    }

    /// The receiver answered (whatever it said): it is not hung.
    pub(crate) fn answered(&self, channel: ChannelId) {
        self.lock().remove(&channel);
    }
}

/// What a dispatch pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchReport {
    pub sent: usize,
    pub retried: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub postponed: usize,
    /// Held back by a silence.
    pub suppressed: usize,
}

impl DispatchReport {
    pub(crate) fn count(&mut self, o: Outcome) {
        match o {
            Outcome::Sent => self.sent += 1,
            Outcome::Retried => self.retried += 1,
            Outcome::Failed => self.failed += 1,
            Outcome::Cancelled => self.cancelled += 1,
            Outcome::Postponed => self.postponed += 1,
            Outcome::Suppressed => self.suppressed += 1,
            Outcome::Skipped => {}
        }
    }
}
