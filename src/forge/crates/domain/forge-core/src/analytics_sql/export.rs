//! Stored log events as a file: plain text, tab-separated values or Parquet.
//!
//! The engine writes the format itself and the bytes pass through in small
//! chunks, so an export of any size takes little memory.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::ServiceId;
use crate::analytics::AnalyticsError;
use crate::logs::SearchLimits;

/// Largest chunk of an export, in bytes.
pub const EXPORT_CHUNK_BYTES: usize = 256 * 1024;
/// Seconds an export may run, slow downloads included.
pub const EXPORT_TIMEOUT_SECS: u32 = 6 * 3_600;

/// The columns of a TSV or Parquet export, in order. `time` is the event
/// time in UTC.
pub const EXPORT_COLUMNS: [&str; 15] = [
    "time",
    "level",
    "service_id",
    "server_id",
    "source",
    "stack",
    "container_name",
    "container_id",
    "stream",
    "message",
    "message_template",
    "exception",
    "trace_id",
    "span_id",
    "properties",
];

/// File format of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    /// One line per event: time, level, where it came from, the message.
    Txt,
    /// Every column, tab-separated under a header. Tabs, line breaks and
    /// backslashes in values are written as `\t`, `\n`, `\r` and `\\`.
    Tsv,
    /// Every column, compressed with Zstandard.
    Parquet,
}

impl ExportFormat {
    /// The file extension, without the dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Tsv => "tsv",
            Self::Parquet => "parquet",
        }
    }
}

/// Whose events an export holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum ExportScope {
    All,
    /// Events of no service, such as syslog.
    NoService,
    /// One service, which may have been removed since.
    Service(ServiceId),
}

impl ExportScope {
    /// The SQL condition on `column`, which holds the service id; both
    /// engines read it.
    #[must_use]
    pub fn condition(self, column: &str) -> String {
        match self {
            Self::All => "1 = 1".into(),
            Self::NoService => format!("{column} IS NULL"),
            // A typed id: hex digits and dashes only.
            Self::Service(id) => format!("{column} = '{id}'"),
        }
    }
}

/// One export to run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogExport {
    pub scope: ExportScope,
    pub format: ExportFormat,
    /// Threads and memory the engine may use (the log search limits).
    #[serde(default)]
    pub limits: SearchLimits,
    /// The export stops when less disk than this is free, in bytes.
    #[serde(default)]
    pub min_free_bytes: u64,
}

/// The bytes of a running export. Dropping it stops the export.
#[async_trait]
pub trait ExportChunks: Send + std::fmt::Debug {
    /// The next bytes, never empty; `None` at the end of the file. After an
    /// error the file is incomplete.
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, AnalyticsError>;
}
