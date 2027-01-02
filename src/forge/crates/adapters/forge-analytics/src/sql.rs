//! Administrators' SQL on ClickHouse (D-297).
//!
//! A query runs with `readonly = 1`: ClickHouse itself then refuses writes,
//! changed settings and the table functions that reach files, URLs and other
//! servers. What it can read is what Forge's ClickHouse user may read.

use std::time::Duration;

use async_trait::async_trait;
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{
    AnalyticsSql, DELETE_TIMEOUT_SECS, Dialect, ExportChunks, LogExport, ServiceLogs, SqlColumn, SqlOutcome,
    SqlRequest, SqlRows, Statement, StorageGroup, StorageKind, StorageStats, StorageTable, largest_first,
    parse_statement,
};
use serde::Deserialize;
use serde_json::Value;

use crate::ClickHouse;
use crate::clickhouse::Query;
use crate::export::Export;

/// The tables rows can be deleted from: `(name, group, event time in ms)`.
const TABLES: [(&str, StorageKind, &str); 6] = [
    ("app_logs", StorageKind::Logs, "toUnixTimestamp64Milli(ts)"),
    ("node_metrics_1m", StorageKind::Metrics, "toInt64(toUnixTimestamp(minute)) * 1000"),
    ("container_metrics_1m", StorageKind::Metrics, "toInt64(toUnixTimestamp(minute)) * 1000"),
    ("node_top_processes_1m", StorageKind::Processes, "toInt64(toUnixTimestamp(minute)) * 1000"),
    ("node_metrics_1h", StorageKind::Rollups, "toInt64(toUnixTimestamp(hour)) * 1000"),
    ("container_metrics_1h", StorageKind::Rollups, "toInt64(toUnixTimestamp(hour)) * 1000"),
];

const GROUPS: [StorageKind; 4] =
    [StorageKind::Logs, StorageKind::Metrics, StorageKind::Processes, StorageKind::Rollups];

/// `JSONCompact`, with the exception ClickHouse puts in it on failure.
#[derive(Debug, Default, Deserialize)]
struct Answer {
    #[serde(default)]
    meta: Vec<Meta>,
    #[serde(default)]
    data: Vec<Vec<Value>>,
    exception: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Meta {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

pub(crate) fn unavailable(e: impl std::fmt::Display) -> AnalyticsError {
    AnalyticsError::Unavailable(e.to_string())
}

/// ClickHouse's message without its code and version:
/// `Code: 47. DB::Exception: Unknown .. (UNKNOWN_IDENTIFIER) (version ..)`.
pub(crate) fn message(raw: &str) -> String {
    let m = raw.split_once("DB::Exception: ").map_or(raw, |(_, m)| m);

    m.split(" (version ").next().unwrap_or(m).trim().to_owned()
}

/// A value as text; `null` stays `None`.
fn cell(v: Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s),
        v => Some(v.to_string()),
    }
}

impl ClickHouse {
    /// Runs a read-only statement; refused SQL is `Invalid`.
    async fn ask(&self, sql: String, limit: u32, q: &SqlRequest) -> Result<Answer, AnalyticsError> {
        let secs = q.limits.timeout_secs.max(1);
        let mut settings = vec![
            ("readonly", "1".to_owned()),
            ("limit", limit.to_string()),
            ("max_execution_time", secs.to_string()),
            ("default_format", "JSONCompact".to_owned()),
            // Digits of a 64-bit integer survive a browser as text only.
            ("output_format_json_quote_64bit_integers", "1".to_owned()),
        ];

        if q.limits.threads > 0 {
            settings.push(("max_threads", q.limits.threads.to_string()));
        }

        if q.limits.memory_bytes > 0 {
            settings.push(("max_memory_usage", q.limits.memory_bytes.to_string()));
        }

        let res = self
            .post()
            .query(&[("database", self.database())])
            .query(&settings)
            .timeout(Duration::from_secs(u64::from(secs) + 5))
            .body(sql)
            .send()
            .await
            .map_err(unavailable)?;
        let ok = res.status().is_success();
        let text = res.text().await.map_err(unavailable)?;

        match serde_json::from_str::<Answer>(&text) {
            Ok(Answer { exception: Some(e), .. }) => Err(AnalyticsError::Invalid(message(&e))),
            Ok(a) if ok => Ok(a),
            // Another version answers an error as plain text, or breaks off
            // the JSON with it.
            _ if text.contains("DB::Exception: ") => {
                let line = text.lines().rfind(|l| l.contains("DB::Exception: ")).unwrap_or(&text);
                Err(AnalyticsError::Invalid(message(line)))
            }
            _ if ok => Err(AnalyticsError::Invalid("leave out FORMAT; the result is shown as a table".into())),
            _ => Err(unavailable(text.lines().next().unwrap_or("no answer"))),
        }
    }

    async fn select(&self, sql: String, q: &SqlRequest) -> Result<SqlRows, AnalyticsError> {
        // One row more than asked for tells whether there are more.
        let a = self.ask(sql, q.limit.saturating_add(1), q).await?;
        let columns = a.meta.into_iter().map(|m| SqlColumn { name: m.name, kind: m.kind }).collect();
        let mut out = SqlRows { columns, ..SqlRows::default() };
        let mut used = 0;

        for row in a.data {
            if !out.push(row.into_iter().map(cell).collect(), q.limit, &mut used) {
                break;
            }
        }

        Ok(out)
    }

    /// Rows that match; run read-only, it also proves that the condition is
    /// one that only reads.
    async fn matching(&self, table: &str, filter: &str, q: &SqlRequest) -> Result<u64, AnalyticsError> {
        let sql = format!("SELECT toString(count()) FROM {table} WHERE (\n{filter}\n)");
        let a = self.ask(sql, 1, q).await?;
        let n = a.data.into_iter().next().and_then(|r| r.into_iter().next()).and_then(cell);

        n.and_then(|n| n.parse().ok()).ok_or_else(|| unavailable("the count was not a number"))
    }

    async fn delete(&self, table: &str, filter: &str) -> Result<(), AnalyticsError> {
        let q = Query { sql: format!("ALTER TABLE {table} DELETE WHERE (\n{filter}\n)"), params: Vec::new() };
        let settings = [
            ("mutations_sync", "1".to_owned()),
            // Also the HTTP timeout; ClickHouse finishes a started mutation.
            ("max_execution_time", DELETE_TIMEOUT_SECS.to_string()),
        ];

        self.send_with(Some(self.database()), q, None, &settings).await.map(drop).map_err(|e| {
            AnalyticsError::Invalid(format!(
                "the delete was not confirmed: {}; ClickHouse may still be finishing it",
                message(&e.to_string())
            ))
        })
    }
}

#[derive(Debug, Deserialize)]
struct PartRow {
    table: String,
    rows: u64,
    bytes: u64,
    parts: u64,
}

#[derive(Debug, Deserialize)]
struct ColumnRow {
    table: String,
    name: String,
    kind: String,
}

#[derive(Debug, Deserialize)]
struct Span {
    lo: i64,
    hi: i64,
}

#[async_trait]
impl AnalyticsSql for ClickHouse {
    async fn storage(&self) -> Result<StorageStats, AnalyticsError> {
        let q = |sql: String| Query { sql, params: Vec::new() };
        let parts: Vec<PartRow> = self
            .rows(q("SELECT table, sum(rows) AS rows, sum(bytes_on_disk) AS bytes, count() AS parts \
                 FROM system.parts WHERE active AND database = currentDatabase() GROUP BY table"
                .into()))
            .await
            .map_err(unavailable)?;
        let columns: Vec<ColumnRow> = self
            .rows(q("SELECT table, name, type AS kind FROM system.columns WHERE database = currentDatabase() \
                 ORDER BY table, position"
                .into()))
            .await
            .map_err(unavailable)?;
        let mut groups: Vec<StorageGroup> =
            GROUPS.iter().map(|k| StorageGroup { kind: *k, bytes: 0, files: 0, tables: Vec::new() }).collect();

        for (name, kind, time) in TABLES {
            let part = parts.iter().find(|p| p.table == name);
            let (rows, bytes, files) = part.map_or((0, 0, 0), |p| (p.rows, p.bytes, p.parts));

            let span = if rows == 0 {
                None
            } else {
                let sql = format!("SELECT min({time}) AS lo, max({time}) AS hi FROM {name}");
                self.rows::<Span>(q(sql)).await.map_err(unavailable)?.into_iter().next()
            };

            if let Some(g) = groups.iter_mut().find(|g| g.kind == kind) {
                g.bytes += bytes;
                g.files += files;
                g.tables.push(StorageTable {
                    name: name.to_owned(),
                    rows,
                    bytes: Some(bytes),
                    oldest: span.as_ref().map(|s| s.lo),
                    newest: span.map(|s| s.hi),
                    columns: columns
                        .iter()
                        .filter(|c| c.table == name)
                        .map(|c| SqlColumn { name: c.name.clone(), kind: c.kind.clone() })
                        .collect(),
                });
            }
        }

        Ok(StorageStats { engine: "clickhouse".into(), groups })
    }

    async fn log_services(&self) -> Result<Vec<ServiceLogs>, AnalyticsError> {
        let sql = "SELECT toString(service_id) AS service_id, count() AS rows, \
             sum(length(message) + length(message_template) + length(exception) + length(properties)) AS text_bytes, \
             toUnixTimestamp64Milli(min(app_logs.ts)) AS oldest, toUnixTimestamp64Milli(max(app_logs.ts)) AS newest \
             FROM app_logs GROUP BY app_logs.service_id";
        let all = self.rows::<ServiceLogs>(Query { sql: sql.into(), params: Vec::new() }).await;

        Ok(largest_first(all.map_err(unavailable)?))
    }

    async fn run(&self, q: &SqlRequest) -> Result<SqlOutcome, AnalyticsError> {
        let statement =
            parse_statement(&q.sql, Dialect::ClickHouse).map_err(|e| AnalyticsError::Invalid(e.to_string()))?;

        let (table, filter) = match statement {
            Statement::Read(sql) => return Ok(SqlOutcome::Rows(self.select(sql, q).await?)),
            Statement::Delete { table, filter } => (table, filter.unwrap_or_else(|| "1".into())),
        };

        let Some((table, ..)) = TABLES.into_iter().find(|(name, ..)| *name == table) else {
            let names = TABLES.map(|(name, ..)| name).join(", ");
            return Err(AnalyticsError::Invalid(format!("rows can be deleted from {names}, not from `{table}`")));
        };

        let rows = self.matching(table, &filter, q).await?;

        if !q.confirm {
            return Ok(SqlOutcome::WouldDelete { table: table.into(), rows });
        }

        if rows > 0 {
            self.delete(table, &filter).await?;
        }

        Ok(SqlOutcome::Deleted { table: table.into(), rows })
    }

    async fn export_logs(&self, q: &LogExport) -> Result<Box<dyn ExportChunks>, AnalyticsError> {
        Ok(Box::new(Export::new(self.clone(), q.clone()).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_lose_the_code_and_version() {
        assert_eq!(
            message(
                "Code: 47. DB::Exception: Unknown identifier 'x'. (UNKNOWN_IDENTIFIER) (version 24.8.14.39 (official build))"
            ),
            "Unknown identifier 'x'. (UNKNOWN_IDENTIFIER)"
        );
        assert_eq!(message("plain"), "plain");
    }

    #[test]
    fn cells_are_text() {
        assert_eq!(cell(Value::Null), None);
        assert_eq!(cell(serde_json::json!("9007199254740993")), Some("9007199254740993".into()));
        assert_eq!(cell(serde_json::json!([1, 2])), Some("[1,2]".into()));
    }
}
