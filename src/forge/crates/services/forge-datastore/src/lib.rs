//! The main data store (D-358): what the database behind Forge holds and how
//! much room that takes, clearing finished history from it, and giving the
//! room back to the disk. The API handler authorizes and audits.

mod view;

use std::sync::Arc;

use forge_core::datastore::{DataStore, StoreEngine, StoreFacts, StoreHistory};
use forge_core::{Clock, DomainError, DomainResult, Timestamp};
use serde::Serialize;
use tokio::sync::Mutex;

pub use view::{AreaView, DataStoreView, Retention};

/// Audit action: old history was cleared.
pub const AUDIT_CLEAR: &str = "server.datastore.clear";
/// Audit action: the database file was compacted.
pub const AUDIT_COMPACT: &str = "server.datastore.compact";

/// The most data a running Forge compacts. Everything that wants to write
/// waits for it, and gives up after five seconds; this much took under four
/// seconds when measured.
pub const MAX_COMPACT_BYTES: u64 = 200 * 1024 * 1024;

const DAY_MS: i64 = 86_400_000;
/// How long the figures are kept: reading them walks the whole file.
const FRESH_MS: i64 = 30_000;
/// Entries deleted in one transaction, so other writers get their turn.
const BATCH: u32 = 500;
/// Transactions of one request.
const MAX_BATCHES: u32 = 100;
/// The largest age that may be asked for, in days.
const MAX_DAYS: u32 = 3650;

/// Why the data store was not changed.
#[derive(Debug, thiserror::Error)]
pub enum DataStoreError {
    #[error("older_than_days: {min} to {MAX_DAYS}")]
    Days { min: u32 },
    #[error("the data store is being cleared or compacted; try again when that is done")]
    Busy,
    #[error("PostgreSQL reuses the room of deleted data by itself; there is nothing to compact")]
    NothingToCompact,
    #[error(
        "the database holds {used_mib} MiB, too much to compact while Forge runs (at most {} MiB): \
         stop Forge and run `forge-server db compact`",
        MAX_COMPACT_BYTES / (1024 * 1024)
    )]
    TooLarge { used_mib: u64 },
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// What clearing did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Cleared {
    pub what: StoreHistory,
    pub older_than_days: u32,
    /// Entries deleted.
    pub removed: u64,
    /// Whether some are left because one request deletes a limited number.
    pub more: bool,
}

/// The size of the file before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Compacted {
    pub before_bytes: u64,
    pub after_bytes: u64,
}

/// The figures and the housekeeping of the main data store.
#[derive(Debug)]
pub struct DataStoreAdmin {
    store: Arc<dyn DataStore>,
    clock: Arc<dyn Clock>,
    retention: Retention,
    /// The last figures and when they were read.
    figures: Mutex<Option<(Timestamp, StoreFacts)>>,
    /// Held while history is cleared or the file compacted.
    working: Mutex<()>,
}

impl DataStoreAdmin {
    #[must_use]
    pub fn new(store: Arc<dyn DataStore>, clock: Arc<dyn Clock>, retention: Retention) -> Self {
        Self { store, clock, retention, figures: Mutex::default(), working: Mutex::default() }
    }

    /// What the data store holds, by area.
    pub async fn view(&self) -> DomainResult<DataStoreView> {
        let (read_at, facts) = self.figures().await?;

        Ok(view::build(read_at, facts, &self.retention))
    }

    /// How many entries [`Self::clear`] would delete.
    pub async fn count(&self, what: StoreHistory, older_than_days: u32) -> Result<u64, DataStoreError> {
        let before = self.before(what, older_than_days)?;

        Ok(self.store.count_history(what, before).await?)
    }

    /// Deletes finished history older than `older_than_days`. It goes in
    /// batches, each in its own transaction, so what a failure leaves behind
    /// is complete and the next run goes on from there.
    pub async fn clear(&self, what: StoreHistory, older_than_days: u32) -> Result<Cleared, DataStoreError> {
        let before = self.before(what, older_than_days)?;
        let _working = self.working.try_lock().map_err(|_| DataStoreError::Busy)?;
        let mut cleared = Cleared { what, older_than_days, removed: 0, more: true };

        for _ in 0..MAX_BATCHES {
            let n = self.store.clear_history(what, before, BATCH).await?;
            cleared.removed += n;

            if n < u64::from(BATCH) {
                cleared.more = false;
                break;
            }
        }

        *self.figures.lock().await = None;
        tracing::info!(?what, older_than_days, removed = cleared.removed, "history cleared from the data store");

        Ok(cleared)
    }

    /// Gives the free room inside the file back to the disk.
    pub async fn compact(&self) -> Result<Compacted, DataStoreError> {
        let _working = self.working.try_lock().map_err(|_| DataStoreError::Busy)?;
        let before = self.store.facts().await?;

        if before.engine != StoreEngine::Sqlite {
            return Err(DataStoreError::NothingToCompact);
        }

        let used = view::used_bytes(&before);

        if used > MAX_COMPACT_BYTES {
            return Err(DataStoreError::TooLarge { used_mib: used / (1024 * 1024) });
        }

        self.store.compact().await?;
        *self.figures.lock().await = None;
        let after = self.figures().await?.1;

        Ok(Compacted { before_bytes: before.size_bytes, after_bytes: after.size_bytes })
    }

    /// The figures, read again when they are older than [`FRESH_MS`].
    async fn figures(&self) -> DomainResult<(Timestamp, StoreFacts)> {
        // Held while reading, so that two requests read the file once.
        let mut kept = self.figures.lock().await;
        let now = self.clock.now();

        if let Some((at, facts)) = kept.as_ref().filter(|(at, _)| (0..FRESH_MS).contains(&(now.0 - at.0))) {
            return Ok((*at, facts.clone()));
        }

        let facts = self.store.facts().await?;
        *kept = Some((now, facts.clone()));

        Ok((now, facts))
    }

    fn before(&self, what: StoreHistory, days: u32) -> Result<Timestamp, DataStoreError> {
        let min = what.min_days();

        if !(min..=MAX_DAYS).contains(&days) {
            return Err(DataStoreError::Days { min });
        }

        Ok(Timestamp(self.clock.now().0 - i64::from(days) * DAY_MS))
    }
}

#[cfg(test)]
mod tests;
