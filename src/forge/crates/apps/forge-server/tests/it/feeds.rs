//! The console's feeds and statistics (ui-replacement plan, "API
//! additions"): the audit export and the client address on audit entries,
//! job list filters and retry, the deployments feed and its counts, alarm
//! statistics and the alarm list's time filters, and delivery retry.

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start, user_with_role};

fn now_ms() -> i64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    i64::try_from(d.as_millis()).unwrap()
}

#[tokio::test]
async fn audit_entries_carry_the_client_address_and_export_as_csv_or_ndjson() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    for i in 0..3 {
        let (s, c) = admin.post("/api/v1/clusters", json!({ "name": format!("x{i}"), "description": "" })).await;
        assert_eq!(s, StatusCode::CREATED, "{c}");
    }

    let (_, page) = admin.get("/api/v1/audit/page?action=cluster.&limit=10").await;
    let entries = page["entries"].as_array().unwrap();
    assert!(entries.len() >= 3, "{page}");

    // CSV: the header, then one line per matching entry, newest first.
    let (s, csv) = admin.get("/api/v1/audit/export?format=csv&action=cluster.").await;
    assert_eq!(s, StatusCode::OK);
    let csv = csv.as_str().unwrap().to_owned();
    let mut lines = csv.lines();
    let header = format!("\u{feff}{}", forge_audit::CSV_HEADER);
    assert_eq!(lines.next(), Some(header.as_str()), "Excel needs the byte order mark");
    let rows: Vec<&str> = lines.collect();
    assert_eq!(rows.len(), entries.len(), "{csv}");
    assert!(rows.iter().all(|r| r.contains("cluster.")), "{csv}");

    // NDJSON: one entry object per line.
    let (s, nd) = admin.get("/api/v1/audit/export?format=ndjson&action=cluster.").await;
    assert_eq!(s, StatusCode::OK);

    let text = match nd {
        Value::String(t) => t,
        // A single line parses as JSON on its own.
        other => other.to_string(),
    };

    let parsed: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(parsed.len(), entries.len());
    assert!(parsed.iter().all(|e| e["action"].as_str().unwrap().starts_with("cluster.")));

    // An unknown outcome matches nothing: only the header.
    let (_, empty) = admin.get("/api/v1/audit/export?outcome=bogus").await;
    assert_eq!(empty.as_str().unwrap().trim(), header);

    // Each export is on record with where the request came from, a refusal
    // included.
    let (_, exports) = admin.get("/api/v1/audit/page?action=audit.export&limit=50").await;
    let exports = exports["entries"].as_array().unwrap();
    assert!(exports.len() >= 3, "{exports:?}");
    assert!(exports.iter().all(|e| e["source_ip"] == "127.0.0.1"), "{exports:?}");

    let op = user_with_role(&h, &admin, "op@example.com", "operator", "platform:root").await;
    let (s, _) = op.get("/api/v1/audit/export").await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (_, denied) = admin.get("/api/v1/audit/page?action=audit.export&outcome=denied").await;
    assert_eq!(denied["entries"].as_array().unwrap().len(), 1, "{denied}");
}

#[tokio::test]
async fn job_list_filters_are_checked_and_retry_needs_a_finished_job() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // Filters: all of them together answer an array; bad values are 400.
    let path = format!(
        "/api/v1/jobs?kind=agent.command&resource=workspace:{}&principal=user:{}&since=1&before={}&limit=900",
        h.default_org,
        forge_core::UserId::new(),
        now_ms()
    );
    let (s, list) = admin.get(&path).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    assert_eq!(list, json!([]));
    assert_eq!(admin.get("/api/v1/jobs?resource=nonsense").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(admin.get("/api/v1/jobs?principal=robot:1").await.0, StatusCode::BAD_REQUEST);

    // A cursor in the far past returns nothing.
    let (_, old) = admin.get("/api/v1/jobs?before=1").await;
    assert_eq!(old, json!([]));

    // Retrying a job that does not exist is refused, never queued.
    let (s, body) = admin.post(&format!("/api/v1/jobs/{}/retry", forge_core::JobId::new()), json!({})).await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN, "{s} {body}");
}

#[tokio::test]
async fn deployments_feed_and_stats_answer_bounded_lists() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    let (s, feed) = admin.get("/api/v1/deployments?limit=1000").await;
    assert_eq!(s, StatusCode::OK, "{feed}");
    assert_eq!(feed, json!([]));

    // Hour buckets from five hours back: the current hour is the last one.
    let since = now_ms() - 5 * 3_600_000;
    let (s, stats) = admin.get(&format!("/api/v1/deployments/stats?bucket=hour&since={since}")).await;
    assert_eq!(s, StatusCode::OK, "{stats}");
    let buckets = stats["buckets"].as_array().unwrap();
    assert!((6..=7).contains(&buckets.len()), "{stats}");
    assert!(buckets.iter().all(|b| b["total"] == 0 && b["failed"] == 0 && b["rolled_back"] == 0));
    assert!(buckets.windows(2).all(|w| w[1]["t"].as_i64().unwrap() - w[0]["t"].as_i64().unwrap() == 3_600_000));

    // The default is days, at most 200 even from the epoch.
    let (_, days) = admin.get("/api/v1/deployments/stats?since=0").await;
    assert_eq!(days["buckets"].as_array().unwrap().len(), 200);
    assert_eq!(admin.get("/api/v1/deployments/stats?bucket=week").await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn alarm_stats_time_filters_and_delivery_retry() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    let (s, stats) = admin.get("/api/v1/alarms/stats").await;
    assert_eq!(s, StatusCode::OK, "{stats}");
    let days = stats["per_day"].as_array().unwrap();
    assert!(!days.is_empty() && days.len() <= 200);
    assert_eq!(stats["per_rule"], json!([]));
    assert_eq!(stats["mttr_ms"], json!(null));
    assert_eq!(stats["deliveries"], json!({ "sent": 0, "failed": 0, "pending": 0 }));

    // Time filters and cursors on the alarm list.
    let (s, none) = admin.get("/api/v1/alarms?since=1&until=2").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(none, json!([]));
    assert_eq!(admin.get(&format!("/api/v1/alarms?before=5:{}", forge_core::AlarmId::new())).await.0, StatusCode::OK);
    assert_eq!(admin.get("/api/v1/alarms?before=yesterday").await.0, StatusCode::BAD_REQUEST);

    // A delivery that does not exist cannot be retried.
    let missing = format!("/api/v1/notification-deliveries/{}/retry", forge_core::DeliveryId::new());
    assert_eq!(admin.post(&missing, json!({})).await.0, StatusCode::NOT_FOUND);
}
