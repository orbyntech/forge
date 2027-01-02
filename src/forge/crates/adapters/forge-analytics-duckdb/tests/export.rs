//! Log exports from the DuckDB store (D-297): what each format holds, and
//! that nothing is left behind.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use forge_analytics_duckdb::{DuckDb, DuckDbConfig, Limits};
use forge_core::analytics::{AnalyticsError, AnalyticsStore, Retention};
use forge_core::analytics_sql::{AnalyticsSql, EXPORT_COLUMNS, ExportFormat, ExportScope, LogExport};
use forge_core::logs::{IngestContext, SearchLimits, parse_batch};
use forge_core::{Clock, ManualClock, ServiceId, Timestamp};

/// 2026-11-22T10:00:00Z
const T0: i64 = 1_795_341_600_000;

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
    async fn store(&self, service: ServiceId, body: &str) {
        let cx = IngestContext { service_id: service, server_id: None, node_ts: None, now: self.clock.now() };
        self.db.write_logs(&parse_batch(body, cx).unwrap()).await.unwrap();
    }

    async fn bytes(&self, scope: ExportScope, format: ExportFormat) -> Vec<u8> {
        let mut chunks = self.db.export_logs(&export(scope, format)).await.unwrap();
        let mut all = Vec::new();

        while let Some(c) = chunks.next_chunk().await.unwrap() {
            assert!(!c.is_empty());
            all.extend(c);
        }

        all
    }

    async fn text(&self, scope: ExportScope, format: ExportFormat) -> String {
        String::from_utf8(self.bytes(scope, format).await).unwrap()
    }

    /// Waits until no export file is left.
    async fn no_files_left(&self) {
        let deadline = Instant::now() + Duration::from_secs(20);

        while std::fs::read_dir(self.dir.path().join("duckdb/exports")).unwrap().count() > 0 {
            assert!(Instant::now() < deadline, "an export file was left behind");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn export(scope: ExportScope, format: ExportFormat) -> LogExport {
    LogExport { scope, format, limits: SearchLimits::default(), min_free_bytes: 0 }
}

fn line(time: &str, message: &str) -> String {
    format!("{}\n", serde_json::json!({ "@t": time, "@l": "Error", "@m": message, "@x": "boom\nat main" }))
}

#[tokio::test]
async fn text_is_in_order_across_days_and_keeps_each_value() {
    let l = lab().await;
    let (api, other) = (ServiceId::new(), ServiceId::new());
    l.store(api, &(line("2026-11-22T09:00:01.5Z", "second") + &line("2026-11-22T09:00:00Z", "a \"b\"\t\\ c"))).await;
    l.store(other, &line("2026-11-22T09:00:00Z", "not mine")).await;
    l.clock.advance(Duration::from_secs(86_400));
    l.store(api, &line("2026-11-23T09:00:00Z", "third")).await;

    let txt = l.text(ExportScope::Service(api), ExportFormat::Txt).await;
    assert_eq!(
        txt,
        "2026-11-22T09:00:00.000Z Error a \"b\"\t\\ c\nboom\nat main\n\
         2026-11-22T09:00:01.500Z Error second\nboom\nat main\n\
         2026-11-23T09:00:00.000Z Error third\nboom\nat main\n"
    );

    let all = l.text(ExportScope::All, ExportFormat::Txt).await;
    assert!(all.contains(&format!("Error {other} not mine")), "every service: a line names its own: {all}");
    assert_eq!(l.text(ExportScope::NoService, ExportFormat::Txt).await, "");

    let tsv = l.text(ExportScope::Service(api), ExportFormat::Tsv).await;
    let rows: Vec<Vec<&str>> = tsv.lines().map(|r| r.split('\t').collect()).collect();
    assert_eq!(rows.len(), 4, "one header, one line per event: {tsv}");
    assert_eq!(rows[0], EXPORT_COLUMNS);
    assert!(rows.iter().all(|r| r.len() == EXPORT_COLUMNS.len()), "{tsv}");
    assert_eq!((rows[1][0], rows[1][1], rows[1][2]), ("2026-11-22T09:00:00.000Z", "Error", api.to_string().as_str()));
    assert_eq!((rows[1][9], rows[1][11]), ("a \"b\"\\t\\\\ c", "boom\\nat main"));
    assert_eq!(rows[3][9], "third");
    l.no_files_left().await;
}

#[tokio::test]
async fn parquet_reads_back_with_its_types() {
    let l = lab().await;
    let api = ServiceId::new();
    l.store(api, &(line("2026-11-22T09:00:00Z", "one") + &line("2026-11-22T09:00:01Z", "two"))).await;
    l.clock.advance(Duration::from_secs(86_400));
    l.store(ServiceId::new(), &line("2026-11-23T09:00:00Z", "three")).await;

    let file = l.dir.path().join("logs.parquet");
    std::fs::write(&file, l.bytes(ExportScope::All, ExportFormat::Parquet).await).unwrap();
    let c = duckdb::Connection::open_in_memory().unwrap();
    let from = format!("FROM read_parquet('{}')", file.display());
    let (n, newest, mine): (u64, String, u64) = c
        .query_row(
            &format!("SELECT count(*), max(time)::VARCHAR, count(*) FILTER (service_id = '{api}') {from}"),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!((n, newest.as_str(), mine), (3, "2026-11-23 09:00:00", 2));
    let columns: String = c
        .query_row(&format!("SELECT string_agg(column_name, ' ') FROM (DESCRIBE SELECT * {from})"), [], |r| r.get(0))
        .unwrap();
    assert_eq!(columns, EXPORT_COLUMNS.join(" "));
    l.no_files_left().await;
}

#[tokio::test]
async fn an_empty_store_gives_valid_files() {
    let l = lab().await;
    assert_eq!(l.text(ExportScope::All, ExportFormat::Txt).await, "");
    assert_eq!(l.text(ExportScope::All, ExportFormat::Tsv).await, EXPORT_COLUMNS.join("\t") + "\n");
    let parquet = l.bytes(ExportScope::All, ExportFormat::Parquet).await;
    assert!(parquet.starts_with(b"PAR1") && parquet.ends_with(b"PAR1"));
}

#[tokio::test]
async fn an_abandoned_export_stops_and_cleans_up() {
    let l = lab().await;
    let body: String = (0..5_000).map(|i| line("2026-11-22T09:00:00Z", &format!("{i} {}", "x".repeat(200)))).collect();
    l.store(ServiceId::new(), &body).await;

    let mut chunks = l.db.export_logs(&export(ExportScope::All, ExportFormat::Tsv)).await.unwrap();
    assert!(chunks.next_chunk().await.unwrap().is_some());
    drop(chunks);
    l.no_files_left().await;

    let q = LogExport { min_free_bytes: u64::MAX, ..export(ExportScope::All, ExportFormat::Txt) };
    let mut chunks = l.db.export_logs(&q).await.unwrap();
    assert_eq!(chunks.next_chunk().await, Err(AnalyticsError::DiskLow));
    assert_eq!(chunks.next_chunk().await, Ok(None), "nothing follows an error");
    l.no_files_left().await;
}

/// A day larger than one slice, stored newest first: the slices leave no
/// line out, repeat none and keep the order, also inside a crowded second.
#[tokio::test]
async fn a_day_written_in_slices_is_whole_and_in_order() {
    const BATCHES: usize = 12;
    const PER_BATCH: usize = 500;
    let l = lab().await;
    let service = ServiceId::new();
    let pad = "x".repeat(6_000);

    for batch in (0..BATCHES).rev() {
        let body: String = (0..PER_BATCH)
            .rev()
            .map(|i| {
                let ms = batch * PER_BATCH + i;
                line(&format!("2026-11-22T09:00:{:02}.{:03}Z", ms / 1000, ms % 1000), &format!("{ms:05} {pad}"))
            })
            .collect();
        l.store(service, &body).await;
    }

    let txt = l.text(ExportScope::Service(service), ExportFormat::Txt).await;
    assert!(txt.len() > 32 * 1024 * 1024, "more than two slices: {}", txt.len());
    let seen: Vec<usize> = txt.lines().filter(|r| r.starts_with("2026-")).map(|r| r[31..36].parse().unwrap()).collect();
    assert_eq!(seen, (0..BATCHES * PER_BATCH).collect::<Vec<_>>());
    let tsv = l.text(ExportScope::Service(service), ExportFormat::Tsv).await;
    assert_eq!(tsv.lines().count(), BATCHES * PER_BATCH + 1, "one header");
    l.no_files_left().await;
}
