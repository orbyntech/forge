//! A missing `forge-analytics-worker` binary (on every OS): reported with
//! its path, no restart loop, and a typed 503 from analytics endpoints.

use std::time::{Duration, Instant};

use reqwest::StatusCode;

use crate::common::*;

/// Without the worker binary there is no restart loop: the status says
/// `binary_missing` with the path, and analytics endpoints answer 503
/// `analytics_worker_missing` without the path (ingest senders get it too), while the rest of
/// forge-server works.
#[tokio::test]
async fn a_missing_worker_binary_is_reported_not_restarted() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("no-such-forge-analytics-worker");
    let h = start_configured({
        let bin = bin.clone();
        move |c| {
            c.analytics.engine = forge_telemetry::analytics_engine::AnalyticsEngine::Memory;
            c.analytics.worker_binary = Some(bin);
        }
    })
    .await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let deadline = Instant::now() + Duration::from_secs(30);

    let status = loop {
        let (s, v) = admin.get("/api/v1/analytics/status").await;
        assert_eq!(s, StatusCode::OK, "{v}");

        if v["worker"]["status"] == "binary_missing" {
            break v;
        }

        assert!(Instant::now() < deadline, "never reported the missing binary: {v}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };

    let path = bin.display().to_string();
    let why = status["worker"]["last_error"].as_str().unwrap_or_default();
    assert!(why.contains(&path) && why.contains("worker_binary"), "{status}");
    assert_eq!(status["worker"]["restarts"], 0, "no restart loop: {status}");
    assert!(status["last_error"].as_str().unwrap_or_default().contains(&path), "{status}");

    let (s, e) = admin.get("/api/v1/logs").await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("analytics_worker_missing")), "{e}");
    assert!(!e["detail"].as_str().unwrap_or_default().contains(&path), "the path stays out of the body: {e}");

    let (s, _) = admin.get("/api/v1/servers").await;
    assert_eq!(s, StatusCode::OK);
}
