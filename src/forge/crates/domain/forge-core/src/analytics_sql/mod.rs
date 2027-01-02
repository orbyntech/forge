//! SQL on the analytics store for administrators: what the store holds
//! (sizes and row counts), one `SELECT` or `DELETE` at a time, and queries
//! saved under a name (D-297).
//!
//! The store mixes the rows of every environment, so SQL on it is
//! authorized as `analytics.query` on the workspace, never per service.

mod export;
mod saved;
mod statement;

pub use export::*;
pub use saved::*;
pub use statement::*;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::analytics::AnalyticsError;
use crate::logs::SearchLimits;

/// Rows a query returns when the request names no limit.
pub const DEFAULT_ROWS: u32 = 500;
/// Most rows one query returns.
pub const MAX_ROWS: u32 = 5_000;
/// Most text one answer carries, in bytes; the rest of the rows is left out.
pub const MAX_RESULT_BYTES: usize = 8 * 1024 * 1024;
/// Longest value shown of one cell, in bytes.
pub const MAX_CELL_BYTES: usize = 8 * 1024;
/// Most services [`AnalyticsSql::log_services`] lists, the largest first.
pub const MAX_LOG_SERVICES: usize = 500;
/// Seconds a `DELETE` may run.
pub const DELETE_TIMEOUT_SECS: u32 = 120;

/// One column of a table or a result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlColumn {
    pub name: String,
    /// The engine's own type name (`VARCHAR`, `DateTime`).
    pub kind: String,
}

/// One table a query can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageTable {
    pub name: String,
    pub rows: u64,
    /// Size on disk; `None` when the engine keeps several tables in one file.
    pub bytes: Option<u64>,
    /// Event time of the oldest and newest row, epoch ms.
    pub oldest: Option<i64>,
    pub newest: Option<i64>,
    pub columns: Vec<SqlColumn>,
}

/// What a group of tables holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageKind {
    Logs,
    /// Per-minute node and container metrics.
    Metrics,
    Processes,
    /// Hourly history.
    Rollups,
}

/// Tables that share files and a retention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageGroup {
    pub kind: StorageKind,
    /// Size on disk.
    pub bytes: u64,
    /// Files (DuckDB) or active parts (ClickHouse).
    pub files: u64,
    pub tables: Vec<StorageTable>,
}

/// What the store holds now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageStats {
    /// `duckdb`, `clickhouse` or `embedded`: which SQL dialect applies.
    pub engine: String,
    pub groups: Vec<StorageGroup>,
}

/// The stored log events of one service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceLogs {
    /// `None`: events of no service, such as syslog and container output.
    pub service_id: Option<String>,
    pub rows: u64,
    /// Bytes of their text (message, template, exception and properties)
    /// before the engine compresses it.
    pub text_bytes: u64,
    /// Event time of the oldest and newest event, epoch ms.
    pub oldest: i64,
    pub newest: i64,
}

/// Sorts by size, the largest first, and keeps [`MAX_LOG_SERVICES`].
#[must_use]
pub fn largest_first(mut all: Vec<ServiceLogs>) -> Vec<ServiceLogs> {
    all.sort_by(|a, b| b.text_bytes.cmp(&a.text_bytes).then_with(|| a.service_id.cmp(&b.service_id)));
    all.truncate(MAX_LOG_SERVICES);

    all
}

/// One statement to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlRequest {
    pub sql: String,
    /// Most rows to return, 1 to [`MAX_ROWS`].
    pub limit: u32,
    /// Run a `DELETE`; without it the matching rows are only counted.
    pub confirm: bool,
    /// Engine limits of the query (the log search limits).
    #[serde(default)]
    pub limits: SearchLimits,
}

/// The rows of a query. Every value is text, so 64-bit integers keep their
/// digits in a browser; `None` is SQL `NULL`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SqlRows {
    pub columns: Vec<SqlColumn>,
    pub rows: Vec<Vec<Option<String>>>,
    /// The query has more rows than were returned.
    pub truncated: bool,
}

impl SqlRows {
    /// Adds `row`, unless the answer already holds `limit` rows or
    /// [`MAX_RESULT_BYTES`]; then it is marked truncated. `used` counts bytes.
    pub fn push(&mut self, row: Vec<Option<String>>, limit: u32, used: &mut usize) -> bool {
        let row: Vec<Option<String>> = row.into_iter().map(|v| v.map(cut_cell)).collect();
        let size: usize = row.iter().map(|v| v.as_ref().map_or(4, String::len) + 4).sum();
        let full = u32::try_from(self.rows.len()).unwrap_or(u32::MAX) >= limit;

        if full || *used + size > MAX_RESULT_BYTES {
            self.truncated = true;
            return false;
        }

        *used += size;
        self.rows.push(row);

        true
    }
}

/// `s` cut to [`MAX_CELL_BYTES`] on a character boundary.
fn cut_cell(mut s: String) -> String {
    if s.len() > MAX_CELL_BYTES {
        let end = (0..=MAX_CELL_BYTES).rev().find(|i| s.is_char_boundary(*i)).unwrap_or(0);
        s.truncate(end);
        s.push('…');
    }

    s
}

/// What a statement did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SqlOutcome {
    /// A `SELECT`.
    Rows(SqlRows),
    /// A `DELETE` without `confirm`: how many rows it matches now.
    WouldDelete { table: String, rows: u64 },
    /// A confirmed `DELETE`.
    Deleted { table: String, rows: u64 },
}

/// SQL and storage figures of an analytics store.
#[async_trait]
pub trait AnalyticsSql: Send + Sync + std::fmt::Debug {
    /// Sizes and row counts of every table.
    async fn storage(&self) -> Result<StorageStats, AnalyticsError>;
    /// The log events per service. Reads the text of every event, so it is
    /// slower than [`Self::storage`].
    async fn log_services(&self) -> Result<Vec<ServiceLogs>, AnalyticsError>;
    /// Runs one statement. SQL the engine refuses is
    /// [`AnalyticsError::Invalid`] with the engine's message.
    async fn run(&self, q: &SqlRequest) -> Result<SqlOutcome, AnalyticsError>;
    /// Starts writing stored log events as a file. Text formats are in order
    /// of the day the events were received, then of event time; Parquet
    /// keeps the stored order.
    async fn export_logs(&self, q: &LogExport) -> Result<Box<dyn ExportChunks>, AnalyticsError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_stop_at_the_limit_and_long_cells_are_cut() {
        let (mut r, mut used) = (SqlRows::default(), 0);
        assert!(r.push(vec![Some("é".repeat(MAX_CELL_BYTES)), None], 1, &mut used));
        assert!(!r.truncated);
        let cell = r.rows[0][0].as_ref().unwrap();
        assert!(cell.len() <= MAX_CELL_BYTES + 3 && cell.ends_with('…'));

        assert!(!r.push(vec![None, None], 1, &mut used));
        assert!(r.truncated);
        assert_eq!(r.rows.len(), 1);

        let (mut r, mut used) = (SqlRows::default(), MAX_RESULT_BYTES);
        assert!(!r.push(vec![None], 10, &mut used), "the byte limit holds too");
    }

    #[test]
    fn outcomes_name_their_kind() {
        let v = serde_json::to_value(SqlOutcome::Deleted { table: "app_logs".into(), rows: 3 }).unwrap();
        assert_eq!(v, serde_json::json!({ "kind": "deleted", "table": "app_logs", "rows": 3 }));
        let v = serde_json::to_value(SqlOutcome::Rows(SqlRows::default())).unwrap();
        assert_eq!(v["kind"], "rows");
    }
}
