//! Administrators' SQL on the store (D-297). It has its own few slots, so it
//! never takes one from log searches, and runs under the same time, thread
//! and memory limits as a search.

use std::sync::Arc;

use forge_analytics_proto::WorkerError;
use forge_analytics_proto::tuning::Tuning;
use forge_core::analytics_sql::{
    AnalyticsSql, ExportChunks, LogExport, ServiceLogs, SqlOutcome, SqlRequest, StorageStats,
};
use tokio::sync::{Semaphore, SemaphorePermit, watch};

use crate::analytics::Analytics;

/// Statements and storage reads at once; more answer busy. Opening the
/// Analytics page takes two.
const SLOTS: usize = 4;
/// Log exports at once. They run for as long as the download takes, so they
/// have slots of their own.
const EXPORTS: usize = 2;

/// Runs statements on the configured store.
#[derive(Debug)]
pub struct Sql {
    analytics: Arc<Analytics>,
    /// `None`: the store has no SQL (the memory store of the tests).
    store: Option<Arc<dyn AnalyticsSql>>,
    tuning: watch::Receiver<Tuning>,
    slots: Semaphore,
    exports: Semaphore,
}

impl Sql {
    #[must_use]
    pub fn new(
        analytics: Arc<Analytics>,
        store: Option<Arc<dyn AnalyticsSql>>,
        tuning: watch::Receiver<Tuning>,
    ) -> Self {
        Self { analytics, store, tuning, slots: Semaphore::new(SLOTS), exports: Semaphore::new(EXPORTS) }
    }

    /// The store, once it is ready.
    fn store(&self) -> Result<&Arc<dyn AnalyticsSql>, WorkerError> {
        self.analytics.usable()?;

        self.store.as_ref().ok_or_else(|| WorkerError::Invalid { reason: "this analytics engine has no SQL".into() })
    }

    /// The store and a slot on it.
    fn ready(&self) -> Result<(&Arc<dyn AnalyticsSql>, SemaphorePermit<'_>), WorkerError> {
        let store = self.store()?;
        let slot = self.slots.try_acquire().map_err(|_| WorkerError::SearchBusy)?;

        Ok((store, slot))
    }

    pub async fn storage(&self) -> Result<StorageStats, WorkerError> {
        let (store, _slot) = self.ready()?;

        Ok(store.storage().await?)
    }

    pub async fn log_services(&self) -> Result<Vec<ServiceLogs>, WorkerError> {
        let (store, _slot) = self.ready()?;

        Ok(store.log_services().await?)
    }

    pub async fn run(&self, mut q: SqlRequest) -> Result<SqlOutcome, WorkerError> {
        let (store, _slot) = self.ready()?;
        q.limits = self.tuning.borrow().search_limits();

        Ok(store.run(&q).await?)
    }

    /// Starts an export; its slot is held until the permit is dropped.
    pub async fn export(&self, mut q: LogExport) -> Result<(Box<dyn ExportChunks>, SemaphorePermit<'_>), WorkerError> {
        let store = self.store()?;
        let slot = self.exports.try_acquire().map_err(|_| WorkerError::SearchBusy)?;

        {
            let tuning = self.tuning.borrow();
            q.limits = tuning.search_limits();
            q.min_free_bytes = tuning.min_free_disk_bytes();
        }

        Ok((store.export_logs(&q).await?, slot))
    }
}
