//! Audit log export: the entries one filter matches, newest first, as CSV or
//! JSON lines, read in keyset pages so the whole export never sits in memory.
//! At most [`MAX_EXPORT_ROWS`] entries; narrow the filter for older ones.

use std::sync::Arc;

use forge_core::model::{AuditEntry, AuditFilter};
use forge_core::ports::AuditRepository;
use forge_core::{DomainError, DomainResult};
use serde::{Deserialize, Serialize};

use crate::AuditLog;

/// Most entries one export holds.
pub const MAX_EXPORT_ROWS: usize = 100_000;

/// Entries read from the store per page.
const PAGE: usize = 500;

/// The CSV header line, in column order.
pub const CSV_HEADER: &str = "seq,id,at,actor,action,resource,workspace_id,outcome,source_ip,details,hash";

/// The file format of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    /// Comma-separated values with a header line (RFC 4180).
    Csv,
    /// One JSON entry per line, the shape `/audit/page` returns.
    Ndjson,
}

impl ExportFormat {
    /// The media type of the answer.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Ndjson => "application/x-ndjson",
        }
    }

    /// The file name extension.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Ndjson => "ndjson",
        }
    }

    /// One entry as one line, without the line break.
    pub fn line(self, e: &AuditEntry) -> DomainResult<String> {
        match self {
            Self::Csv => Ok(csv_line(e)),
            Self::Ndjson => serde_json::to_string(e).map_err(DomainError::internal),
        }
    }
}

/// One entry as a CSV line, in [`CSV_HEADER`] order.
#[must_use]
pub fn csv_line(e: &AuditEntry) -> String {
    let fields = [
        e.seq.to_string(),
        e.id.clone(),
        e.at.0.to_string(),
        e.actor.clone(),
        e.action.clone(),
        e.resource.clone(),
        // An absent workspace or address is an empty field.
        e.workspace_id.map_or_else(String::new, |w| w.to_string()),
        e.outcome.as_str().to_owned(),
        e.source_ip.as_deref().unwrap_or("").to_owned(),
        e.details.to_string(),
        e.hash.clone(),
    ];

    fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(",")
}

/// A CSV field: quoted when it holds a comma, quote or line break, and with
/// a leading `'` when a spreadsheet would read it as a formula.
#[must_use]
pub fn csv_field(s: &str) -> String {
    let neutral = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_owned() };

    if neutral.contains([',', '"', '\n', '\r']) {
        return format!("\"{}\"", neutral.replace('"', "\"\""));
    }

    neutral
}

/// An export in progress: hands out the text chunk by chunk.
#[derive(Debug)]
pub struct AuditExport {
    repo: Arc<dyn AuditRepository>,
    filter: AuditFilter,
    format: ExportFormat,
    /// Keyset cursor: the `seq` of the last entry handed out.
    cursor: Option<i64>,
    rows: usize,
    started: bool,
    done: bool,
}

impl AuditExport {
    /// The format of this export.
    #[must_use]
    pub const fn format(&self) -> ExportFormat {
        self.format
    }

    /// The next chunk of text (whole lines), or `None` when the export is
    /// complete. After an error the export ends.
    pub async fn next_chunk(&mut self) -> DomainResult<Option<String>> {
        if self.done {
            return Ok(None);
        }

        let mut out = String::new();

        if !self.started {
            self.started = true;

            if self.format == ExportFormat::Csv {
                out.push_str(CSV_HEADER);
                out.push('\n');
            }
        }

        let limit = (MAX_EXPORT_ROWS - self.rows).min(PAGE);

        if limit == 0 {
            self.done = true;

            return Ok((!out.is_empty()).then_some(out));
        }

        // `limit` is at most PAGE, which fits a u32.
        let f = AuditFilter { before: self.cursor, limit: u32::try_from(limit).unwrap_or(500), ..self.filter.clone() };
        let page = match self.repo.search_entries(&f).await {
            Ok(p) => p,
            Err(e) => {
                self.done = true;
                return Err(e);
            }
        };

        self.done = page.len() < limit;
        self.cursor = page.last().map(|e| e.seq).or(self.cursor);
        self.rows += page.len();

        for e in &page {
            out.push_str(&self.format.line(e)?);
            out.push('\n');
        }

        Ok((!out.is_empty()).then_some(out))
    }
}

impl AuditLog {
    /// Starts an export of the entries `filter` matches (its `before` is
    /// where it starts; its `limit` is ignored), newest first.
    #[must_use]
    pub fn export(&self, filter: AuditFilter, format: ExportFormat) -> AuditExport {
        AuditExport {
            repo: self.repo.clone(),
            cursor: filter.before,
            filter,
            format,
            rows: 0,
            started: false,
            done: false,
        }
    }
}
