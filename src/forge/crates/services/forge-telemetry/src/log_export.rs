//! The events of a log search as a file (D-348): CSV or JSON lines, newest
//! first, read page by page so the export never sits in memory.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use forge_core::analytics::{AnalyticsError, AnalyticsReader};
use forge_core::csv::{BYTE_ORDER_MARK, csv_field};
use forge_core::logs::{LogEvent, LogPage, LogQuery, MAX_PAGE_EVENTS};
use forge_core::model::Service;
use forge_core::{ServerId, ServiceId, Timestamp, shown_time};
use serde::{Deserialize, Serialize};

use crate::log_places::{Places, ServicePlace};
use crate::log_view::LogEventView;

/// Audit action of an export.
pub const AUDIT_EXPORT: &str = "logs.export";
/// Most events one export holds.
pub const MAX_EXPORT_EVENTS: u32 = 100_000;
/// Events read first, and the fewest and most read at a time after that.
const FIRST_PAGE: u32 = 500;
const MIN_PAGE: u32 = 50;
/// About how much text one page holds. Every page is a search of its own, so
/// small events are read many at a time and large ones few.
const PAGE_BYTES: usize = 4 * 1024 * 1024;
/// How often, and how many times, a page waits for a free search slot.
const BUSY_WAIT: Duration = Duration::from_millis(250);
const BUSY_TRIES: u32 = 60;

/// The CSV header line, in column order.
pub const CSV_HEADER: &str = "time_utc,level,project,environment,service,node,source,container,stream,message,exception,trace_id,span_id,event_type,id,properties";

/// The file format of an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFileFormat {
    /// Comma-separated values with a header line, for spreadsheets.
    Csv,
    /// One event per line, the shape `GET /logs` returns plus the names of
    /// its environment and project.
    Ndjson,
}

impl LogFileFormat {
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
}

/// The names an export writes instead of ids.
#[derive(Debug)]
pub struct ExportNames {
    /// The services the caller may read.
    pub services: HashMap<ServiceId, Service>,
    places: HashMap<ServiceId, ServicePlace>,
    nodes: HashMap<ServerId, String>,
}

impl ExportNames {
    #[must_use]
    pub fn new(services: HashMap<ServiceId, Service>, places: Places) -> Self {
        Self {
            services,
            places: places.services.into_iter().map(|p| (p.id, p)).collect(),
            nodes: places.nodes.into_iter().collect(),
        }
    }
}

/// An event with the names of its place.
#[derive(Debug, Serialize)]
struct ExportedEvent {
    #[serde(flatten)]
    event: LogEventView,
    environment: Option<String>,
    project: Option<String>,
}

/// An export in progress: hands out the text chunk by chunk.
#[derive(Debug)]
pub struct LogExport {
    analytics: Arc<dyn AnalyticsReader>,
    query: LogQuery,
    names: ExportNames,
    format: LogFileFormat,
    left: u32,
    /// Events to read next.
    page: u32,
    started: bool,
}

impl LogExport {
    /// The newest `limit` events that `query` selects.
    #[must_use]
    pub fn new(
        analytics: Arc<dyn AnalyticsReader>,
        query: LogQuery,
        names: ExportNames,
        format: LogFileFormat,
        limit: u32,
    ) -> Self {
        let query = LogQuery { page: LogPage::Older(None), ..query };

        Self { analytics, query, names, format, left: limit.min(MAX_EXPORT_EVENTS), page: FIRST_PAGE, started: false }
    }

    /// The next chunk of text (whole lines), or `None` when the export is
    /// complete. After an error the export ends.
    pub async fn next_chunk(&mut self) -> Result<Option<String>, AnalyticsError> {
        let mut out = String::new();

        if !self.started && self.format == LogFileFormat::Csv {
            out.push(BYTE_ORDER_MARK);
            out.push_str(CSV_HEADER);
            out.push('\n');
        }

        self.started = true;
        self.query.limit = self.left.min(self.page);

        if self.left > 0 {
            let page = match self.page().await {
                Ok(p) => p,
                Err(e) => {
                    self.left = 0;
                    return Err(e);
                }
            };

            self.advance(&page);
            let read = page.len();

            for e in page {
                out.push_str(&self.line(e)?);
                out.push('\n');
            }

            self.page = next_page(read, out.len());
        }

        Ok((!out.is_empty()).then_some(out))
    }

    /// One page; other searches may hold every slot for a while.
    async fn page(&self) -> Result<Vec<LogEvent>, AnalyticsError> {
        let mut tries = 0;

        loop {
            match self.analytics.query_logs(&self.query).await {
                Err(AnalyticsError::SearchBusy) if tries < BUSY_TRIES => {
                    tries += 1;
                    tokio::time::sleep(BUSY_WAIT).await;
                }
                other => return other,
            }
        }
    }

    fn advance(&mut self, page: &[LogEvent]) {
        let read = u32::try_from(page.len()).unwrap_or(u32::MAX);
        self.left = if read < self.query.limit { 0 } else { self.left.saturating_sub(read) };

        if let Some(last) = page.last() {
            self.query.page = LogPage::Older(Some(last.cursor()));

            // Lets the engine skip the newer days it already read.
            self.query.to = Some(Timestamp(last.ts.0 + 1));
        }
    }

    fn line(&self, e: LogEvent) -> Result<String, AnalyticsError> {
        let place = e.service_id.and_then(|id| self.names.places.get(&id));
        let row = ExportedEvent {
            environment: place.and_then(|p| p.environment.clone()),
            project: place.and_then(|p| p.project.clone()),
            event: LogEventView::new(e, &self.names.services, &self.names.nodes),
        };

        match self.format {
            LogFileFormat::Csv => Ok(csv_line(&row)),
            LogFileFormat::Ndjson => {
                serde_json::to_string(&row).map_err(|e| AnalyticsError::Unavailable(e.to_string()))
            }
        }
    }
}

/// How many events fill about [`PAGE_BYTES`], going by the last `read` events
/// that took `bytes`.
fn next_page(read: usize, bytes: usize) -> u32 {
    let each = (bytes / read.max(1)).max(1);

    u32::try_from(PAGE_BYTES / each).unwrap_or(u32::MAX).clamp(MIN_PAGE, MAX_PAGE_EVENTS)
}

/// `2025-11-16 09:30:00.250`, which spreadsheets read as a time.
fn time_utc(ms: i64) -> String {
    format!("{}.{:03}", shown_time::utc(Timestamp(ms)).trim_end_matches(" UTC"), ms.rem_euclid(1000))
}

/// One event in [`CSV_HEADER`] order.
fn csv_line(row: &ExportedEvent) -> String {
    let e = &row.event;

    // An absent value is an empty field.
    let text = |v: &Option<String>| v.as_deref().map_or_else(String::new, csv_field);

    let properties = if e.properties.is_empty() {
        String::new()
    } else {
        serde_json::Value::Object(e.properties.clone()).to_string()
    };

    [
        time_utc(e.ts),
        csv_field(e.level_name.as_deref().unwrap_or(e.level.as_str())),
        text(&row.project),
        text(&row.environment),
        text(&e.service),
        text(&e.node),
        e.source.as_str().to_owned(),
        text(&e.container_name),
        e.stream.map_or_else(String::new, |s| s.as_str().to_owned()),
        csv_field(&e.message),
        text(&e.exception),
        text(&e.trace_id),
        text(&e.span_id),
        e.event_type.clone(),
        e.id.to_string(),
        csv_field(&properties),
    ]
    .join(",")
}

#[cfg(test)]
mod tests;
