//! Log exports from ClickHouse (D-297): the engine writes the format and
//! streams it over HTTP; the bytes pass through as they arrive.
//!
//! Text is one query per day of receipt, each sorted by event time, so the
//! sort stays the size of a day and the first bytes leave early.

use std::collections::VecDeque;
use std::time::Duration;

use async_trait::async_trait;
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{
    EXPORT_COLUMNS, EXPORT_TIMEOUT_SECS, ExportChunks, ExportFormat, ExportScope, LogExport,
};
use serde::Deserialize;

use crate::ClickHouse;
use crate::clickhouse::Query;
use crate::sql::{message, unavailable};

/// Seconds a slow download may keep the engine waiting.
const SEND_TIMEOUT_SECS: u32 = 300;

/// Named with its table: a selected column has the same name.
const SERVICE: &str = "app_logs.service_id";

/// The event time as `2026-11-22T10:00:00.123Z`.
const TIME: &str = "concat(replaceOne(toString(app_logs.ts), ' ', 'T'), 'Z')";

/// The `SELECT` list for `q`.
fn columns(q: &LogExport) -> String {
    if q.format == ExportFormat::Txt {
        // The service is named by the file when it holds only one.
        let origin = match q.scope {
            ExportScope::Service(_) => "container_name",
            _ => "if(container_name != '', toString(container_name), ifNull(toString(service_id), toString(source)))",
        };

        return format!(
            "concat({TIME}, ' ', level, ' ', if({origin} != '', concat({origin}, ' '), ''), message, \
             if(exception != '', concat('\\n', exception), '')) AS line"
        );
    }

    let time = if q.format == ExportFormat::Parquet { "app_logs.ts" } else { TIME };
    let rest = EXPORT_COLUMNS.iter().skip(1).map(|c| match *c {
        c @ ("service_id" | "server_id") => format!("toString(app_logs.{c}) AS {c}"),
        c => format!("app_logs.{c} AS {c}"),
    });

    std::iter::once(format!("{time} AS time")).chain(rest).collect::<Vec<_>>().join(", ")
}

/// The statement for one day (`None`: every day at once).
fn statement(q: &LogExport, day: Option<u32>, first: bool) -> String {
    let format = match q.format {
        ExportFormat::Txt => "TSVRaw",
        ExportFormat::Tsv if first => "TSVWithNames",
        ExportFormat::Tsv => "TSV",
        ExportFormat::Parquet => "Parquet",
    };

    let day = day.map_or(String::new(), |d| format!(" AND toYYYYMMDD(ingest_ts) = {d} ORDER BY app_logs.ts"));

    format!("SELECT {} FROM app_logs WHERE {}{day} FORMAT {format}", columns(q), q.scope.condition(SERVICE))
}

#[derive(Debug, Deserialize)]
struct Day {
    day: u32,
}

/// An export under way.
#[derive(Debug)]
pub(crate) struct Export {
    db: ClickHouse,
    q: LogExport,
    statements: VecDeque<String>,
    body: Option<reqwest::Response>,
}

impl Export {
    pub(crate) async fn new(db: ClickHouse, q: LogExport) -> Result<Self, AnalyticsError> {
        let statements = if q.format == ExportFormat::Parquet {
            VecDeque::from([statement(&q, None, true)])
        } else {
            let sql = format!(
                "SELECT DISTINCT toYYYYMMDD(ingest_ts) AS day FROM app_logs WHERE {} ORDER BY day",
                q.scope.condition(SERVICE)
            );
            let days = db.rows::<Day>(Query { sql, params: Vec::new() }).await.map_err(unavailable)?;

            // No events: day 0 has none either, but it writes the header.
            let days = if days.is_empty() { vec![Day { day: 0 }] } else { days };

            days.iter().enumerate().map(|(i, d)| statement(&q, Some(d.day), i == 0)).collect()
        };

        Ok(Self { db, q, statements, body: None })
    }

    async fn send(&self, sql: String) -> Result<reqwest::Response, AnalyticsError> {
        let mut settings = vec![
            ("readonly", "1".to_owned()),
            ("max_execution_time", EXPORT_TIMEOUT_SECS.to_string()),
            ("http_send_timeout", SEND_TIMEOUT_SECS.to_string()),
            ("format_tsv_null_representation", String::new()),
            ("output_format_parquet_compression_method", "zstd".to_owned()),
            ("output_format_parquet_string_as_string", "1".to_owned()),
        ];

        if self.q.limits.threads > 0 {
            settings.push(("max_threads", self.q.limits.threads.to_string()));
        }

        if self.q.limits.memory_bytes > 0 {
            settings.push(("max_memory_usage", self.q.limits.memory_bytes.to_string()));

            // A day that does not fit in memory is sorted on disk.
            settings.push(("max_bytes_before_external_sort", (self.q.limits.memory_bytes / 2).to_string()));
        }

        let res = self
            .db
            .post()
            .query(&[("database", self.db.database())])
            .query(&settings)
            .timeout(Duration::from_secs(u64::from(EXPORT_TIMEOUT_SECS)))
            .body(sql)
            .send()
            .await
            .map_err(unavailable)?;

        if res.status().is_success() {
            return Ok(res);
        }

        let text = res.text().await.map_err(unavailable)?;

        Err(unavailable(message(text.lines().next().unwrap_or("no answer"))))
    }

    async fn next(&mut self) -> Result<Option<Vec<u8>>, AnalyticsError> {
        loop {
            let Some(body) = &mut self.body else {
                let Some(sql) = self.statements.pop_front() else { return Ok(None) };
                self.body = Some(self.send(sql).await?);

                continue;
            };

            match body.chunk().await.map_err(unavailable)? {
                Some(bytes) if bytes.is_empty() => {}
                Some(bytes) => return Ok(Some(bytes.into())),
                None => self.body = None,
            }
        }
    }
}

#[async_trait]
impl ExportChunks for Export {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, AnalyticsError> {
        let r = self.next().await;

        // Nothing follows an error.
        if r.is_err() {
            self.body = None;
            self.statements.clear();
        }

        r
    }
}
