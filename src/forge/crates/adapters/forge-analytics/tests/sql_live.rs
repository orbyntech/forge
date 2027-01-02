//! Administrators' SQL (D-297) against a real ClickHouse; see `live.rs` for
//! `FORGE_TEST_CLICKHOUSE_URL`. Skipped without it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

use forge_analytics::{ClickHouse, ClickHouseTarget};
use forge_core::analytics::{AnalyticsError, AnalyticsStore, NodeProcessMinute, Retention};
use forge_core::analytics_sql::{
    AnalyticsSql, EXPORT_COLUMNS, ExportFormat, ExportScope, LogExport, SqlOutcome, SqlRequest, StorageKind,
};
use forge_core::logs::SearchLimits;
use forge_core::{ServerId, Timestamp};

#[tokio::test]
async fn sql_reads_and_deletes_and_reaches_nothing_else() {
    let Ok(url) = std::env::var("FORGE_TEST_CLICKHOUSE_URL") else {
        eprintln!("FORGE_TEST_CLICKHOUSE_URL not set; skipped");
        return;
    };

    let pw = std::env::var("FORGE_TEST_CLICKHOUSE_PASSWORD").ok();
    let ch = ClickHouse::new(ClickHouseTarget::from_url(&url, pw.as_deref(), "clickhouse").unwrap()).unwrap();
    let r = Retention { node_metrics_days: 7, top_processes_days: 7, node_rollup_days: 365, app_logs_days: 30 };
    ch.migrate(r).await.unwrap();
    let ask = |sql: String, confirm| {
        let ch = &ch;
        async move { ch.run(&SqlRequest { sql, limit: 2, confirm, limits: SearchLimits::default() }).await }
    };

    let node = ServerId::new();
    let now =
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()).unwrap();
    let minute = Timestamp(now / 60_000 * 60_000);
    let rows: Vec<NodeProcessMinute> = (0..4)
        .map(|pid| NodeProcessMinute {
            server_id: node,
            minute,
            pid,
            name: "p".into(),
            user: "u".into(),
            cpu: 1.0,
            mem: 9_007_199_254_740_993,
            cmd: String::new(),
        })
        .collect();
    ch.write_top_processes(&rows).await.unwrap();

    let mine = format!("server_id = '{node}'");
    let sql = format!("SELECT pid, mem, NULL AS x FROM node_top_processes_1m WHERE {mine} ORDER BY pid; -- done");
    let Ok(SqlOutcome::Rows(got)) = ask(sql, false).await else { panic!("no rows") };
    assert_eq!((got.rows.len(), got.truncated), (2, true));
    assert_eq!(got.rows[1], [Some("1".into()), Some("9007199254740993".into()), None]);
    assert_eq!(got.columns[0].kind, "UInt32");

    for sql in [
        "SELECT * FROM file('/etc/passwd', 'LineAsString')",
        "SELECT * FROM url('http://127.0.0.1:8123/', 'LineAsString')",
        "SELECT * FROM remote('127.0.0.1', system.one)",
        "SELECT 1 SETTINGS readonly = 0",
        "SELECT 1; SELECT 2",
        "SELECT 1 FORMAT CSV",
        "SELECT nope",
        "DROP TABLE node_top_processes_1m",
        "INSERT INTO node_top_processes_1m SELECT 1",
        "DELETE FROM forge_schema",
        "DELETE FROM node_top_processes_1m WHERE nope = 1",
        "DELETE FROM node_top_processes_1m WHERE pid IN (SELECT 1)",
    ] {
        let r = ask(sql.into(), true).await;
        assert!(matches!(r, Err(AnalyticsError::Invalid(_))), "{sql}: {r:?}");
    }

    let delete = format!("DELETE FROM node_top_processes_1m WHERE {mine} AND pid < 3");
    let table = || "node_top_processes_1m".to_owned();
    assert_eq!(ask(delete.clone(), false).await, Ok(SqlOutcome::WouldDelete { table: table(), rows: 3 }));
    assert_eq!(ask(delete.clone(), true).await, Ok(SqlOutcome::Deleted { table: table(), rows: 3 }));
    assert_eq!(ask(delete, false).await, Ok(SqlOutcome::WouldDelete { table: table(), rows: 0 }));

    for (n, service) in [(1, forge_core::ServiceId::new()), (3, forge_core::ServiceId::new())] {
        let body = "{\"@t\":\"2026-11-22T09:00:00Z\",\"@mt\":\"hi\"}\n".repeat(n);
        let cx = forge_core::logs::IngestContext {
            service_id: service,
            server_id: None,
            node_ts: None,
            now: Timestamp(now),
        };
        ch.write_logs(&forge_core::logs::parse_batch(&body, cx).unwrap()).await.unwrap();
        let all = ch.log_services().await.unwrap();
        let got = all.iter().find(|s| s.service_id == Some(service.to_string())).unwrap();
        assert_eq!(got.rows, n as u64);
        assert!(got.text_bytes > 0 && got.oldest == got.newest, "{got:?}");
    }

    let s = ch.storage().await.unwrap();
    let g = s.groups.iter().find(|g| g.kind == StorageKind::Processes).unwrap();
    assert!(g.bytes > 0 && g.files > 0 && g.tables[0].rows >= 1, "{g:?}");
    assert_eq!(g.tables[0].newest, Some(minute.0));
    assert!(g.tables[0].columns.iter().any(|c| c.name == "cmd"));
}

#[tokio::test]
async fn logs_are_exported_in_every_format() {
    let Ok(url) = std::env::var("FORGE_TEST_CLICKHOUSE_URL") else {
        eprintln!("FORGE_TEST_CLICKHOUSE_URL not set; skipped");
        return;
    };

    let pw = std::env::var("FORGE_TEST_CLICKHOUSE_PASSWORD").ok();
    let ch = ClickHouse::new(ClickHouseTarget::from_url(&url, pw.as_deref(), "clickhouse").unwrap()).unwrap();
    let r = Retention { node_metrics_days: 7, top_processes_days: 7, node_rollup_days: 365, app_logs_days: 30 };
    ch.migrate(r).await.unwrap();
    let service = forge_core::ServiceId::new();
    let now =
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()).unwrap();

    // Received on two days; within a day in the order of event time.
    for (at, body) in [
        (now, "{\"@t\":\"2026-11-23T09:00:00Z\",\"@l\":\"Error\",\"@m\":\"third\"}\n"),
        (
            now - 86_400_000,
            "{\"@t\":\"2026-11-22T09:00:01.5Z\",\"@l\":\"Error\",\"@m\":\"second\",\"@x\":\"boom\\nat main\"}\n\
             {\"@t\":\"2026-11-22T09:00:00Z\",\"@l\":\"Error\",\"@m\":\"a \\\"b\\\"\\t\\\\ c\"}\n",
        ),
    ] {
        let cx =
            forge_core::logs::IngestContext { service_id: service, server_id: None, node_ts: None, now: Timestamp(at) };
        ch.write_logs(&forge_core::logs::parse_batch(body, cx).unwrap()).await.unwrap();
    }

    let bytes = |scope, format| {
        let ch = &ch;
        async move {
            let q = LogExport { scope, format, limits: SearchLimits::default(), min_free_bytes: 0 };
            let mut chunks = ch.export_logs(&q).await.unwrap();
            let mut all = Vec::new();

            while let Some(c) = chunks.next_chunk().await.unwrap() {
                all.extend(c);
            }

            all
        }
    };

    let mine = ExportScope::Service(service);
    assert_eq!(
        String::from_utf8(bytes(mine, ExportFormat::Txt).await).unwrap(),
        "2026-11-22T09:00:00.000Z Error a \"b\"\t\\ c\n\
         2026-11-22T09:00:01.500Z Error second\nboom\nat main\n\
         2026-11-23T09:00:00.000Z Error third\n"
    );
    let all = String::from_utf8(bytes(ExportScope::All, ExportFormat::Txt).await).unwrap();
    assert!(all.contains(&format!("Error {service} third")), "{all}");

    let tsv = String::from_utf8(bytes(mine, ExportFormat::Tsv).await).unwrap();
    let rows: Vec<Vec<&str>> = tsv.lines().map(|r| r.split('\t').collect()).collect();
    assert_eq!(rows.len(), 4, "{tsv}");
    assert_eq!(rows[0], EXPORT_COLUMNS);
    assert_eq!((rows[1][0], rows[1][9]), ("2026-11-22T09:00:00.000Z", "a \"b\"\\t\\\\ c"));
    assert_eq!((rows[1][3], rows[2][11]), ("", "boom\\nat main"), "no node is an empty field");

    let parquet = bytes(mine, ExportFormat::Parquet).await;
    assert!(parquet.starts_with(b"PAR1") && parquet.ends_with(b"PAR1"));

    let nobody = ExportScope::Service(forge_core::ServiceId::new());
    assert_eq!(bytes(nobody, ExportFormat::Txt).await, b"");
    let header = String::from_utf8(bytes(nobody, ExportFormat::Tsv).await).unwrap();
    assert_eq!(header, EXPORT_COLUMNS.join("\t") + "\n");
}
