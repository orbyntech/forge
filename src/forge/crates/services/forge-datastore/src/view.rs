//! The figures as the console shows them: tables grouped by what they are
//! for.

use std::collections::BTreeMap;

use forge_core::Timestamp;
use forge_core::datastore::{StoreArea, StoreEngine, StoreFacts, StoreTable};
use serde::Serialize;

use crate::MAX_COMPACT_BYTES;

/// How many days Forge keeps what it deletes by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    pub activity_days: u32,
    pub notification_days: u32,
    pub health_days: u32,
    pub command_log_days: u32,
}

impl Retention {
    /// `None`: kept until somebody clears it.
    const fn of(&self, area: StoreArea) -> Option<u32> {
        match area {
            StoreArea::Activity => Some(self.activity_days),
            StoreArea::Notifications => Some(self.notification_days),
            StoreArea::HealthHistory => Some(self.health_days),
            StoreArea::CommandLog => Some(self.command_log_days),
            StoreArea::Configuration
            | StoreArea::Jobs
            | StoreArea::Deployments
            | StoreArea::Alarms
            | StoreArea::AuditLog => None,
        }
    }
}

/// The tables of one area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AreaView {
    pub area: StoreArea,
    pub rows: u64,
    pub bytes: u64,
    /// Forge deletes entries of this age by itself; `null`: it keeps them.
    pub keep_days: Option<u32>,
    /// The smallest age that may be cleared; `null`: nothing here may be.
    pub clear_min_days: Option<u32>,
    /// The largest first.
    pub tables: Vec<StoreTable>,
}

/// `GET /api/v1/server/datastore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DataStoreView {
    pub engine: StoreEngine,
    pub version: String,
    pub size_bytes: u64,
    /// Room inside the file that new data fills first; SQLite only.
    pub free_bytes: Option<u64>,
    /// The write-ahead log next to the file; SQLite only.
    pub wal_bytes: Option<u64>,
    /// Whether the row counts are the engine's estimates.
    pub rows_estimated: bool,
    /// Whether this file can be compacted while Forge runs.
    pub can_compact: bool,
    /// When the figures were read.
    pub read_at: Timestamp,
    /// The largest first.
    pub areas: Vec<AreaView>,
}

/// What the data itself takes.
pub(crate) fn used_bytes(f: &StoreFacts) -> u64 {
    f.size_bytes.saturating_sub(f.free_bytes.unwrap_or(0))
}

pub(crate) fn build(read_at: Timestamp, facts: StoreFacts, retention: &Retention) -> DataStoreView {
    let can_compact = facts.engine == StoreEngine::Sqlite && used_bytes(&facts) <= MAX_COMPACT_BYTES;
    let mut by_area: BTreeMap<StoreArea, Vec<StoreTable>> = BTreeMap::new();

    for t in facts.tables {
        by_area.entry(StoreArea::of_table(&t.name)).or_default().push(t);
    }

    let mut areas: Vec<AreaView> = by_area
        .into_iter()
        .map(|(area, mut tables)| {
            tables.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));

            AreaView {
                area,
                rows: tables.iter().map(|t| t.rows).sum(),
                bytes: tables.iter().map(|t| t.bytes).sum(),
                keep_days: retention.of(area),
                clear_min_days: area.history().map(|h| h.min_days()),
                tables,
            }
        })
        .collect();
    areas.sort_by_key(|a| std::cmp::Reverse(a.bytes));

    DataStoreView {
        engine: facts.engine,
        version: facts.version,
        size_bytes: facts.size_bytes,
        free_bytes: facts.free_bytes,
        wal_bytes: facts.wal_bytes,
        rows_estimated: facts.rows_estimated,
        can_compact,
        read_at,
        areas,
    }
}
