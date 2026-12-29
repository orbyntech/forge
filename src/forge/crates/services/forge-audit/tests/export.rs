#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;

use forge_audit::{AuditLog, AuditSigner, ExportFormat, csv_field};
use forge_core::model::{AuditEvent, AuditFilter, AuditOutcome};
use forge_core::{SystemClock, ports::AuditRepository};
use forge_store::Store;
use serde_json::json;

async fn setup() -> (AuditLog, Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("a.db")).await.unwrap();
    let log = AuditLog::new(Arc::new(store.clone()), Arc::new(AuditSigner::generate().unwrap()), Arc::new(SystemClock));

    (log, store, dir)
}

/// Every chunk of an export, joined.
async fn drain(mut export: forge_audit::AuditExport) -> String {
    let mut out = String::new();

    while let Some(chunk) = export.next_chunk().await.unwrap() {
        out.push_str(&chunk);
    }

    out
}

#[test]
fn csv_fields_are_quoted_and_never_formulas() {
    assert_eq!(csv_field("user:alice"), "user:alice");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("=HYPERLINK(1)"), "'=HYPERLINK(1)");
    assert_eq!(csv_field("-1+2"), "'-1+2");
    assert_eq!(csv_field("@x,y"), "\"'@x,y\"");
    assert_eq!(csv_field(""), "");
}

#[test]
fn formats_have_their_media_types() {
    assert_eq!(ExportFormat::Csv.content_type(), "text/csv; charset=utf-8");
    assert_eq!(ExportFormat::Ndjson.extension(), "ndjson");
    let f: ExportFormat = serde_json::from_str("\"ndjson\"").unwrap();
    assert_eq!(f, ExportFormat::Ndjson);
    assert!(serde_json::from_str::<ExportFormat>("\"xml\"").is_err());
}

#[tokio::test]
async fn the_source_address_is_kept_and_covered_by_the_hash() {
    let (log, store, _d) = setup().await;
    let ev = AuditEvent::new("user:alice", "job.retry", "job:1", AuditOutcome::Success)
        .with_source_ip(Some("192.0.2.10".into()));
    log.append(ev).await.unwrap();
    log.append(AuditEvent::new("system:forge", "platform.init", "platform:root", AuditOutcome::Success)).await.unwrap();

    let entries = store.entries_from(1, 10).await.unwrap();
    assert_eq!(entries[0].source_ip.as_deref(), Some("192.0.2.10"));
    assert_eq!(entries[1].source_ip, None);
    assert!(log.verify().await.unwrap().ok);

    // Changing the recorded address breaks the chain.
    sqlx::query("UPDATE audit_log SET source_ip = '198.51.100.1' WHERE seq = 1").execute(store.pool()).await.unwrap();
    assert_eq!(log.verify().await.unwrap().first_invalid.unwrap().0, 1);
}

#[tokio::test]
async fn an_entry_without_an_address_hashes_as_before() {
    let (log, store, _d) = setup().await;
    log.append(AuditEvent::new("user:alice", "auth.login", "platform:root", AuditOutcome::Success)).await.unwrap();
    let e = store.last_entry().await.unwrap().unwrap();

    // The hash input of an entry without an address has no `source_ip` key,
    // so entries written before the column existed still verify.
    let mut with_ip = e.clone();
    with_ip.source_ip = Some("192.0.2.1".into());
    assert_eq!(forge_audit::entry_hash(&e), e.hash);
    assert_ne!(forge_audit::entry_hash(&with_ip), e.hash);
}

#[tokio::test]
async fn an_export_walks_every_page_newest_first() {
    let (log, _store, _d) = setup().await;

    for i in 0..1_203 {
        let outcome = if i % 3 == 0 { AuditOutcome::Denied } else { AuditOutcome::Success };
        let ev = AuditEvent::new("user:alice", "stack.deploy", format!("stack:{i}"), outcome)
            .with_details(json!({ "note": "a, \"quoted\" value" }));
        log.append(ev).await.unwrap();
    }

    let csv = drain(log.export(AuditFilter::default(), ExportFormat::Csv)).await;
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "\u{feff}seq,id,at,actor,action,resource,workspace_id,outcome,source_ip,details,hash");
    assert_eq!(lines.len(), 1 + 1_203);
    assert!(lines[1].starts_with("1203,"), "newest first: {}", lines[1]);
    assert!(lines[1].contains("\"{\"\"note\"\":\"\"a, \\\"\"quoted\\\"\" value\"\"}\""), "{}", lines[1]);

    // Filters apply; NDJSON lines are entries.
    let denied = AuditFilter { outcome: Some(AuditOutcome::Denied), ..AuditFilter::default() };
    let nd = drain(log.export(denied, ExportFormat::Ndjson)).await;
    let rows: Vec<serde_json::Value> = nd.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(rows.len(), 401);
    assert!(rows.iter().all(|r| r["outcome"] == "denied"));
    assert!(rows.windows(2).all(|w| w[0]["seq"].as_i64() > w[1]["seq"].as_i64()));
}

#[tokio::test]
async fn an_empty_export_is_the_header_only() {
    let (log, _store, _d) = setup().await;
    assert_eq!(drain(log.export(AuditFilter::default(), ExportFormat::Csv)).await.lines().count(), 1);
    assert_eq!(drain(log.export(AuditFilter::default(), ExportFormat::Ndjson)).await, "");
}
