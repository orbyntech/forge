//! Administrators' SQL on the day files (D-297).
//!
//! A query names a table (`app_logs`), not a file: every table it reads is a
//! temporary view over that table in all of its files. Before anything runs,
//! DuckDB's own parser turns the statement into a tree and [`check`] accepts
//! it only when it reads those tables; file access is off for the whole
//! instance besides (see `Catalog::open`).

mod check;
mod delete;
mod export;
mod storage;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use duckdb::Connection;
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{
    AnalyticsSql, DELETE_TIMEOUT_SECS, Dialect, ExportChunks, LogExport, ServiceLogs, SqlColumn, SqlOutcome,
    SqlRequest, SqlRows, Statement, StorageStats, largest_first, parse_statement,
};
use tokio::sync::oneshot;

use crate::Error;
use crate::catalog::{Catalog, Lease};
use crate::parts::{Family, Part};
use crate::store::{DuckDb, READ_TIMEOUT, ReadKind};

/// One table a query can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table {
    pub name: &'static str,
    pub family: Family,
    /// The event-time column.
    time: &'static str,
}

const fn table(name: &'static str, family: Family, time: &'static str) -> Table {
    Table { name, family, time }
}

/// The tables with data; the bookkeeping tables stay out of reach.
pub const TABLES: [Table; 6] = [
    table("app_logs", Family::Logs, "ts"),
    table("node_minute", Family::Metrics, "minute"),
    table("container_minute", Family::Metrics, "minute"),
    table("top_process", Family::Processes, "minute"),
    table("node_1h", Family::Rollups, "hour"),
    table("container_1h", Family::Rollups, "hour"),
];

/// The table called `name`; names ignore case, as in SQL.
fn table_named(name: &str) -> Result<Table, Error> {
    TABLES.into_iter().find(|t| t.name.eq_ignore_ascii_case(name)).ok_or_else(|| {
        let names = TABLES.map(|t| t.name).join(", ");

        Error::Invalid(format!("there is no table `{name}` here; the tables are {names}"))
    })
}

/// The engine's message without its source excerpt, which quotes the
/// statement Forge built around the query.
fn sql_error(e: &duckdb::Error) -> Error {
    let text = e.to_string();
    let text = text.split("\nLINE ").next().unwrap_or(&text);

    Error::Invalid(text.trim().to_owned())
}

fn refused(e: Error) -> AnalyticsError {
    match e {
        Error::Invalid(m) => AnalyticsError::Invalid(m),
        Error::Timeout => AnalyticsError::Invalid(
            "the query took longer than the search timeout; narrow it with a condition or raise the timeout".into(),
        ),
        e => AnalyticsError::Unavailable(e.to_string()),
    }
}

/// Defines `tables` as views on `c` and holds their files.
fn views(catalog: &Arc<Catalog>, c: &Connection, tables: &[Table], now: i64) -> Result<Vec<Lease>, Error> {
    let mut held = Vec::with_capacity(tables.len());

    for t in tables {
        let mut lease = catalog.lease(&catalog.files(t.family), false)?;

        // An empty store: today's empty file gives the view its columns.
        if lease.parts().is_empty() {
            lease = catalog.lease(&[Part::at(t.family, now)], true)?;
        }

        let all: Vec<String> =
            lease.parts().iter().map(|p| format!("SELECT * FROM {}.{}", p.alias(), t.name)).collect();
        c.execute_batch(&format!("CREATE OR REPLACE TEMP VIEW {} AS {}", t.name, all.join(" UNION ALL ")))?;
        held.push(lease);
    }

    Ok(held)
}

fn columns(c: &Connection, sql: &str) -> Result<Vec<SqlColumn>, Error> {
    let mut st = c.prepare(&format!("DESCRIBE {sql}")).map_err(|e| sql_error(&e))?;
    let rows = st
        .query_map([], |r| Ok(SqlColumn { name: r.get(0)?, kind: r.get(1)? }))
        .map_err(|e| sql_error(&e))?
        .collect::<Result<_, _>>();

    rows.map_err(|e| sql_error(&e))
}

/// Runs a checked `SELECT` and returns up to `limit` rows as text.
fn select(catalog: &Arc<Catalog>, c: &Connection, sql: &str, limit: u32, now: i64) -> Result<SqlRows, Error> {
    let tables = check::tables_read(c, sql)?;
    let _files = views(catalog, c, &tables, now)?;
    let mut out = SqlRows { columns: columns(c, sql)?, ..SqlRows::default() };
    let width = out.columns.len();

    // One row more than asked for tells whether there are more. The closing
    // bracket is on its own line, so a final `--` comment cannot hide it.
    let wrapped = format!("SELECT CAST(COLUMNS(*) AS VARCHAR) FROM (\n{sql}\n) LIMIT {}", limit.saturating_add(1));
    let mut st = c.prepare(&wrapped).map_err(|e| sql_error(&e))?;
    let mut rows = st.query([]).map_err(|e| sql_error(&e))?;
    let mut used = 0;

    while let Some(r) = rows.next().map_err(|e| sql_error(&e))? {
        let row = (0..width).map(|i| r.get(i)).collect::<Result<Vec<Option<String>>, _>>()?;

        if !out.push(row, limit, &mut used) {
            break;
        }
    }

    Ok(out)
}

/// Rows of `t` that match `filter` now. Also proves that `filter` is one
/// valid condition on `t` alone, which the delete relies on.
fn count(catalog: &Arc<Catalog>, c: &Connection, t: Table, filter: Option<&str>, now: i64) -> Result<u64, Error> {
    let sql = format!("SELECT count(*) FROM {} WHERE (\n{}\n)", t.name, filter.unwrap_or("TRUE"));
    check::condition(c, &sql)?;
    let _files = views(catalog, c, &[t], now)?;

    c.query_row(&sql, [], |r| r.get(0)).map_err(|e| sql_error(&e))
}

impl DuckDb {
    /// Deletes on the writer thread, between batches, on a connection of its
    /// own: stopping it at the time limit never stops a write.
    async fn delete_rows(&self, t: Table, filter: Option<String>) -> Result<u64, Error> {
        let limit = Duration::from_secs(u64::from(DELETE_TIMEOUT_SECS));
        let conn = self.catalog().connect()?;
        let interrupt = conn.interrupt_handle();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (tx, mut rx) = oneshot::channel();
        let job = self.job(Box::new(move |w| {
            let _ = tx.send(delete::rows(w, &conn, t, filter.as_deref(), &stopped));
            Ok(())
        }));
        tokio::pin!(job);

        tokio::select! {
            done = &mut job => done?,
            () = tokio::time::sleep(limit) => {
                stop.store(true, Ordering::SeqCst);
                interrupt.interrupt();
                job.await?;
            }
        }

        rx.try_recv().map_err(|_| Error::Stopped)?
    }
}

#[async_trait]
impl AnalyticsSql for DuckDb {
    async fn storage(&self) -> Result<StorageStats, AnalyticsError> {
        self.read(ReadKind::Search, READ_TIMEOUT, |cat, _, c| storage::stats(cat, c)).await.map_err(refused)
    }

    async fn log_services(&self) -> Result<Vec<ServiceLogs>, AnalyticsError> {
        let all = self.read(ReadKind::Search, READ_TIMEOUT, |cat, _, c| storage::log_services(cat, c)).await;

        Ok(largest_first(all.map_err(refused)?))
    }

    async fn run(&self, q: &SqlRequest) -> Result<SqlOutcome, AnalyticsError> {
        let timeout = match q.limits.timeout_secs {
            0 => READ_TIMEOUT,
            s => Duration::from_secs(u64::from(s)),
        };

        let now = self.now();

        let statement = parse_statement(&q.sql, Dialect::DuckDb).map_err(|e| AnalyticsError::Invalid(e.to_string()))?;

        match statement {
            Statement::Read(sql) => {
                let limit = q.limit;
                let rows = self
                    .read(ReadKind::Search, timeout, move |cat, _, c| select(cat, c, &sql, limit, now))
                    .await
                    .map_err(refused)?;

                Ok(SqlOutcome::Rows(rows))
            }
            Statement::Delete { table, filter } => {
                let t = table_named(&table).map_err(refused)?;
                let f = filter.clone();
                let rows = self
                    .read(ReadKind::Search, timeout, move |cat, _, c| count(cat, c, t, f.as_deref(), now))
                    .await
                    .map_err(refused)?;
                let table = t.name.to_owned();

                if !q.confirm {
                    return Ok(SqlOutcome::WouldDelete { table, rows });
                }

                Ok(SqlOutcome::Deleted { table, rows: self.delete_rows(t, filter).await.map_err(refused)? })
            }
        }
    }

    async fn export_logs(&self, q: &LogExport) -> Result<Box<dyn ExportChunks>, AnalyticsError> {
        Ok(Box::new(export::Export::new(self.catalog(), q.clone(), self.now()).await.map_err(refused)?))
    }
}
