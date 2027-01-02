//! Administrators' SQL on the DuckDB store (D-297): what it reads, what it
//! refuses, and that deletes leave the hourly history and new rows right.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;

use forge_analytics_duckdb::parts::{DAY_MS, HOUR_MS};
use forge_analytics_duckdb::{DuckDb, DuckDbConfig, Limits};
use forge_core::analytics::{AnalyticsError, AnalyticsStore, NodeMinute, Resolution, Retention};
use forge_core::analytics_sql::{AnalyticsSql, SqlOutcome, SqlRequest, SqlRows, StorageKind};
use forge_core::logs::{IngestContext, SearchLimits, parse_batch};
use forge_core::{Clock, ManualClock, ServerId, ServiceId, Timestamp};

/// 2026-11-22T10:00:00Z
const T0: i64 = 1_795_341_600_000;

const DAY: std::time::Duration = std::time::Duration::from_secs(86_400);

const RET: Retention =
    Retention { node_metrics_days: 7, top_processes_days: 7, node_rollup_days: 60, app_logs_days: 30 };

struct Lab {
    dir: tempfile::TempDir,
    clock: Arc<ManualClock>,
    db: Arc<DuckDb>,
}

async fn lab() -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(T0)));
    let cfg = DuckDbConfig {
        dir: dir.path().join("duckdb"),
        limits: Limits { memory_mb: 128, threads: 1 },
        batch_rows: 10_000,
    };
    let db = DuckDb::open(&cfg, clock.clone()).unwrap();
    db.migrate(RET).await.unwrap();

    Lab { dir, clock, db }
}

impl Lab {
    /// `n` lines of `level`, stored now.
    async fn logs(&self, level: &str, n: usize) {
        let now = self.clock.now();
        let body: String = (0..n)
            .map(|i| format!("{{\"@t\":\"2026-11-22T09:00:00Z\",\"@l\":\"{level}\",\"@mt\":\"line {i}\"}}\n"))
            .collect();
        let cx = IngestContext { service_id: ServiceId::new(), server_id: Some(ServerId::new()), node_ts: None, now };
        self.db.write_logs(&parse_batch(&body, cx).unwrap()).await.unwrap();
    }

    async fn minute(&self, node: ServerId, at: i64, cpu: f32) {
        let m = NodeMinute {
            server_id: node,
            minute: Timestamp(at),
            cpu_avg: cpu,
            cpu_max: cpu,
            mem_used: 100,
            mem_total: 200,
            swap_used: 0,
            disk_used: 10,
            disk_total: 20,
            rx: 1,
            tx: 2,
            load1: 0.5,
            samples: 6,
        };
        self.db.write_node_minutes(&[m]).await.unwrap();
    }

    async fn ask(&self, sql: &str, confirm: bool) -> Result<SqlOutcome, AnalyticsError> {
        self.db.run(&SqlRequest { sql: sql.into(), limit: 10, confirm, limits: SearchLimits::default() }).await
    }

    async fn rows(&self, sql: &str) -> SqlRows {
        match self.ask(sql, false).await {
            Ok(SqlOutcome::Rows(r)) => r,
            other => panic!("{sql}: {other:?}"),
        }
    }

    async fn one(&self, sql: &str) -> String {
        self.rows(sql).await.rows[0][0].clone().unwrap()
    }

    async fn refused(&self, sql: &str) -> String {
        match self.ask(sql, true).await {
            Err(AnalyticsError::Invalid(m)) => m,
            other => panic!("{sql}: {other:?}"),
        }
    }
}

fn deleted(table: &str, rows: u64) -> Result<SqlOutcome, AnalyticsError> {
    Ok(SqlOutcome::Deleted { table: table.into(), rows })
}

#[tokio::test]
async fn a_query_reads_a_table_across_its_files() {
    let l = lab().await;
    assert_eq!(l.one("SELECT count(*) FROM app_logs").await, "0", "an empty store has the tables");
    l.logs("Error", 3).await;
    l.clock.advance(DAY);
    l.logs("Debug", 9).await;

    assert_eq!(l.one("SELECT count(*) FROM app_logs").await, "12");
    let r = l
        .rows("WITH e AS (SELECT * FROM APP_LOGS) SELECT level, count(*) AS n, NULL AS x FROM e GROUP BY 1 ORDER BY 2;")
        .await;
    assert_eq!(r.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["level", "n", "x"]);
    assert_eq!(r.columns[1].kind, "BIGINT");
    assert_eq!(r.rows[0], [Some("Error".into()), Some("3".into()), None]);
    assert!(!r.truncated);

    let r = l.rows("SELECT * FROM app_logs -- all of it").await;
    assert_eq!((r.rows.len(), r.truncated), (10, true), "cut to the limit");
    assert_eq!(l.one("SELECT max(range)::UBIGINT + 9007199254740993 FROM range(1)").await, "9007199254740993");
}

#[tokio::test]
async fn queries_reach_nothing_but_the_tables() {
    let l = lab().await;
    let secret = l.dir.path().join("secret.txt");
    std::fs::write(&secret, "secret").unwrap();
    let path = secret.display();
    l.logs("Error", 1).await;
    let part = l.db.catalog().attached()[0].alias();

    for sql in [
        format!("SELECT * FROM read_text('{path}')"),
        format!("SELECT * FROM '{path}'"),
        format!("SELECT (SELECT content FROM read_text('{path}'))"),
        format!("SELECT count(*) FROM app_logs WHERE EXISTS (SELECT 1 FROM read_blob('{path}'))"),
        "WITH x AS (SELECT * FROM glob('/*')) SELECT * FROM x".into(),
        "SELECT * FROM query('SELECT 1')".into(),
        "SELECT * FROM duckdb_settings()".into(),
        "SELECT * FROM meta.settings".into(),
        "SELECT * FROM spool_files".into(),
        format!("SELECT * FROM {part}.app_logs"),
        "SELECT * FROM information_schema.tables".into(),
        "SELECT * FROM (SHOW TABLES)".into(),
        "SELECT 1; SELECT 2".into(),
        format!("COPY app_logs TO '{path}'"),
        format!("ATTACH '{path}'"),
        "DROP TABLE app_logs".into(),
        "UPDATE app_logs SET level = 'x'".into(),
        "SET memory_limit = '1TB'".into(),
        "DELETE FROM spool_files".into(),
        "WITH x AS (SELECT 1) DELETE FROM app_logs".into(),
        "DELETE FROM app_logs WHERE id IN (FROM app_logs SELECT id)".into(),
        "DELETE FROM app_logs WHERE id IN (FROM app_logs)".into(),
        "DELETE FROM app_logs WHERE 1 = 1 RETURNING *".into(),
    ] {
        l.refused(&sql).await;
    }

    // Were the check to miss one, the instance has no file access either.
    let c = l.db.catalog().connect().unwrap();
    assert!(c.execute_batch(&format!("SELECT * FROM read_text('{path}')")).is_err());
    assert!(c.execute_batch("SET enable_external_access = true").is_err());

    assert_eq!(l.one("SELECT count(*) FROM app_logs").await, "1", "nothing was deleted");
    let m = l.refused("SELECT nope FROM app_logs").await;
    assert!(m.contains("nope") && !m.contains("LINE"), "{m}");
    assert!(l.refused("SELECT * FROM logs").await.contains("app_logs"), "names the tables");
}

#[tokio::test]
async fn a_delete_counts_first_and_then_deletes_in_every_file() {
    let l = lab().await;
    l.logs("Debug", 40).await;
    l.logs("Error", 2).await;
    l.clock.advance(DAY);
    l.logs("Debug", 5).await;
    let sql = "DELETE FROM app_logs WHERE level = 'Debug' -- noise";

    assert_eq!(l.ask(sql, false).await, Ok(SqlOutcome::WouldDelete { table: "app_logs".into(), rows: 45 }));
    assert_eq!(l.one("SELECT count(*) FROM app_logs").await, "47", "only counted");
    assert_eq!(l.ask(sql, true).await, deleted("app_logs", 45));
    assert_eq!(l.one("SELECT count(*) FROM app_logs").await, "2");
    assert_eq!(l.ask(sql, true).await, deleted("app_logs", 0));

    // Writing goes on, and no condition means every row.
    l.logs("Error", 3).await;
    assert_eq!(l.ask("DELETE FROM app_logs", true).await, deleted("app_logs", 5));
}

/// Hourly average CPU of `node` at `hour`.
async fn hourly(l: &Lab, node: ServerId, hour: i64) -> Option<f32> {
    let p = l.db.node_series(node, Timestamp(hour), Timestamp(hour + HOUR_MS), Resolution::Hour).await.unwrap();

    p.first().map(|p| p.cpu_avg)
}

#[tokio::test]
async fn deleting_minutes_keeps_the_hourly_history_and_later_minutes() {
    let l = lab().await;
    let node = ServerId::new();
    l.minute(node, T0, 10.0).await;
    l.minute(node, T0 + 60_000, 30.0).await;
    l.minute(node, T0 + 120_000, 50.0).await;

    let sql = format!("DELETE FROM node_minute WHERE minute < {}", T0 + 90_000);
    assert_eq!(l.ask(&sql, true).await, deleted("node_minute", 2));
    assert_eq!(l.one("SELECT count(*) FROM node_minute").await, "1");
    assert_eq!(hourly(&l, node, T0).await, Some(30.0), "the hour keeps the deleted minutes");

    // Minutes stored after the delete are still folded in, once.
    l.minute(node, T0 + HOUR_MS, 70.0).await;
    l.minute(node, T0 + HOUR_MS + 60_000, 90.0).await;
    assert_eq!(hourly(&l, node, T0 + HOUR_MS).await, Some(80.0), "read from the minutes");
    l.db.run_jobs_once().await;
    assert_eq!(l.one(&format!("SELECT sum(n) FROM node_1h WHERE hour = {}", T0 + HOUR_MS)).await, "2");
    assert_eq!(l.one(&format!("SELECT sum(n) FROM node_1h WHERE hour = {T0}")).await, "3");
    assert_eq!(hourly(&l, node, T0 + HOUR_MS).await, Some(80.0));

    // A file of an earlier day, already folded.
    l.clock.advance(DAY);
    l.minute(node, T0 + DAY_MS, 5.0).await;
    assert_eq!(l.ask("DELETE FROM node_minute", true).await, deleted("node_minute", 4));
    l.minute(node, T0 + DAY_MS + HOUR_MS, 7.0).await;
    l.db.run_jobs_once().await;
    assert_eq!(hourly(&l, node, T0 + DAY_MS + HOUR_MS).await, Some(7.0));
    assert_eq!(hourly(&l, node, T0).await, Some(30.0));
}

#[tokio::test]
async fn storage_reports_sizes_counts_and_columns() {
    let l = lab().await;
    l.logs("Error", 3).await;
    l.minute(ServerId::new(), T0, 1.0).await;
    l.clock.advance(DAY);
    l.logs("Error", 4).await;

    let s = l.db.storage().await.unwrap();
    assert_eq!((s.engine.as_str(), s.groups.len()), ("duckdb", 4));
    let logs = s.groups.iter().find(|g| g.kind == StorageKind::Logs).unwrap();
    assert_eq!(logs.files, 2);
    assert!(logs.bytes > 0);
    let t = &logs.tables[0];
    assert_eq!((t.name.as_str(), t.rows, t.bytes), ("app_logs", 7, None));
    assert_eq!((t.oldest, t.newest), (Some(T0 - HOUR_MS), Some(T0 - HOUR_MS)));
    assert!(t.columns.iter().any(|c| c.name == "message" && c.kind == "VARCHAR"));
    let metrics = s.groups.iter().find(|g| g.kind == StorageKind::Metrics).unwrap();
    assert_eq!(metrics.tables.iter().map(|t| t.rows).collect::<Vec<_>>(), [1, 0]);
}

#[tokio::test]
async fn logs_are_measured_per_service_and_a_purge_frees_the_space() {
    let l = lab().await;
    l.logs("Error", 5_000).await;
    l.clock.advance(DAY);
    l.logs("Error", 3).await;

    let all = l.db.log_services().await.unwrap();
    assert_eq!(all.iter().map(|s| s.rows).collect::<Vec<_>>(), [5_000, 3], "the largest first");
    assert!(all[0].text_bytes > all[1].text_bytes && all[1].text_bytes > 0);
    assert_eq!((all[0].oldest, all[0].newest), (T0 - HOUR_MS, T0 - HOUR_MS));

    let before = l.db.storage().await.unwrap().groups;
    let service = all[0].service_id.as_ref().unwrap().parse().unwrap();
    let purge = forge_core::analytics::LogPurge { service: Some(service), before: None };
    assert_eq!(l.db.purge_logs(purge).await.unwrap(), 5_000);

    let left = l.db.log_services().await.unwrap();
    assert_eq!(left, [all[1].clone()]);
    let logs = |g: &[forge_core::analytics_sql::StorageGroup]| {
        g.iter().find(|g| g.kind == StorageKind::Logs).map(|g| g.bytes).unwrap()
    };
    let after = l.db.storage().await.unwrap().groups;
    assert!(logs(&after) < logs(&before), "{} -> {}", logs(&before), logs(&after));
}

/// An export is read while DuckDB writes it, so the file must grow in order:
/// with I/O threads of its own, DuckDB leaves gaps that it fills later.
#[tokio::test]
async fn files_are_written_in_order() {
    assert_eq!(lab().await.one("SELECT current_setting('async_threads')").await, "0");
}
