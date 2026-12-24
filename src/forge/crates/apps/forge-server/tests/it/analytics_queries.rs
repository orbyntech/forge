//! The analytics store for administrators (D-297): who may use it, saved
//! queries, and SQL through a real worker with DuckDB.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::analytics_worker::{ingest, require_or_skip, running, service_with_key};
use crate::common::*;

const RUN: &str = "/api/v1/analytics/query";
const SAVED: &str = "/api/v1/analytics/queries";
const EXPORT: &str = "/api/v1/analytics/logs/export";
const STORAGE: &str = "/api/v1/analytics/storage";

#[tokio::test]
async fn only_admins_and_platform_admins_may_query() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = format!("workspace:{}", h.default_org);
    let mut wsa = user_with_role(&h, &admin, "wsa@example.com", "workspace_admin", &ws).await;
    let mut op = user_with_role(&h, &admin, "op@example.com", "operator", &ws).await;
    step_up(&mut op).await;

    assert_eq!(op.get(STORAGE).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.get(&format!("{STORAGE}/services")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.get(SAVED).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.get(&format!("{EXPORT}?format=txt")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.post(RUN, json!({ "sql": "SELECT 1" })).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.post(SAVED, json!({ "name": "x", "sql": "SELECT 1" })).await.0, StatusCode::FORBIDDEN);

    for c in [&mut admin, &mut wsa] {
        // Allowed as far as the store, which is off in this server.
        let (s, e) = c.get(STORAGE).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("analytics_off")), "{e}");
        assert_eq!(c.get(SAVED).await.0, StatusCode::OK);

        // Running a statement needs MFA.
        let (s, e) = c.post(RUN, json!({ "sql": "SELECT 1" })).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
        let check = format!("{EXPORT}?format=txt&check=true");
        let (s, e) = c.get(&check).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
        step_up(c).await;
        assert_eq!(c.get(&check).await.0, StatusCode::NO_CONTENT);
        let (s, e) = c.get(&format!("{EXPORT}?format=tsv")).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("analytics_off")), "{e}");
        assert_eq!(c.get(&format!("{EXPORT}?format=tsv&service=x")).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(c.get(&format!("{EXPORT}?format=csv")).await.0, StatusCode::BAD_REQUEST);
        let (s, e) = c.post(RUN, json!({ "sql": "SELECT 1" })).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::SERVICE_UNAVAILABLE, Some("analytics_off")), "{e}");
    }

    h.app.stop().await;
}

#[tokio::test]
async fn saved_queries_are_shared_named_once_and_audited() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = format!("workspace:{}", h.default_org);
    let wsa = user_with_role(&h, &admin, "wsa@example.com", "workspace_admin", &ws).await;

    let (s, q) = admin.post(SAVED, json!({ "name": " Old debug lines ", "sql": "DELETE FROM app_logs" })).await;
    assert_eq!((s, q["name"].as_str()), (StatusCode::CREATED, Some("Old debug lines")), "{q}");
    let one = format!("{SAVED}/{}", q["id"].as_str().unwrap());

    let (s, e) = wsa.post(SAVED, json!({ "name": "Old debug lines", "sql": "SELECT 1" })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::CONFLICT, Some("query_name_taken")), "{e}");

    for bad in [json!({ "name": "", "sql": "SELECT 1" }), json!({ "name": "x", "sql": "  " })] {
        assert_eq!(admin.post(SAVED, bad).await.0, StatusCode::BAD_REQUEST);
    }

    let (s, q) = wsa.put(&one, json!({ "name": "Debug lines", "sql": "SELECT 1" })).await;
    assert_eq!(s, StatusCode::OK, "{q}");
    let (_, list) = admin.get(SAVED).await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!((&list["items"][0]["name"], &list["items"][0]["sql"]), (&json!("Debug lines"), &json!("SELECT 1")));

    assert_eq!(admin.call(Method::DELETE, &one, None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(admin.call(Method::DELETE, &one, None).await.0, StatusCode::NO_CONTENT, "idempotent");
    assert_eq!(admin.put(&one, json!({ "name": "x", "sql": "SELECT 1" })).await.0, StatusCode::NOT_FOUND);

    for action in ["create", "update", "delete"] {
        let (_, log) = admin.get(&format!("/api/v1/audit?action=analytics.saved_query.{action}")).await;
        assert_eq!(log.as_array().map(Vec::len), Some(1), "{action}: {log}");
    }

    h.app.stop().await;
}

/// SQL runs in a real worker on DuckDB: counted, confirmed, deleted, audited.
#[cfg(unix)]
#[tokio::test]
async fn sql_runs_on_duckdb_through_the_worker() {
    let Some(bin) = require_or_skip() else { return };
    let h = start_configured(move |c| {
        c.analytics.engine = forge_telemetry::analytics_engine::AnalyticsEngine::Duckdb;
        c.analytics.worker_binary = Some(bin);
    })
    .await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let (service, token) = service_with_key(&h, &admin).await;
    running(&admin, None).await;

    for i in 0..3 {
        let (s, e) = ingest(&h, &token, &format!("line {i}")).await;
        assert_eq!(s, StatusCode::CREATED, "{e}");
    }

    let (s, r) = admin.post(RUN, json!({ "sql": "SELECT message FROM app_logs ORDER BY 1", "limit": 2 })).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!((&r["kind"], &r["truncated"]), (&json!("rows"), &json!(true)), "{r}");
    assert_eq!(r["rows"], json!([["line 0"], ["line 1"]]));

    let (s, e) = admin.post(RUN, json!({ "sql": "SELECT * FROM read_text('/etc/passwd')" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");

    let delete = "DELETE FROM app_logs WHERE message <> 'line 1'";
    let (_, r) = admin.post(RUN, json!({ "sql": delete })).await;
    assert_eq!(r, json!({ "kind": "would_delete", "table": "app_logs", "rows": 2 }));
    let (_, r) = admin.post(RUN, json!({ "sql": delete, "confirm": true })).await;
    assert_eq!(r, json!({ "kind": "deleted", "table": "app_logs", "rows": 2 }));

    let (s, st) = admin.get(STORAGE).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    assert_eq!((&st["engine"], &st["groups"][0]["kind"]), (&json!("duckdb"), &json!("logs")), "{st}");
    assert_eq!(st["groups"][0]["tables"][0]["rows"], 1, "{st}");

    let (s, st) = admin.get(&format!("{STORAGE}/services")).await;
    assert_eq!(s, StatusCode::OK, "{st}");
    assert_eq!((&st["items"][0]["service_id"], &st["items"][0]["rows"]), (&json!(service), &json!(1)), "{st}");

    let url = format!("{}{EXPORT}?format=txt&service={service}&name=logs%20prod/api", h.base);
    let r = admin.http.get(url).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let named = r.headers()["content-disposition"].to_str().unwrap().to_owned();
    assert!(named.starts_with("attachment; filename=\"logs-prod-api.txt\""), "{named}");
    assert_eq!(r.text().await.unwrap(), "2024-05-01T10:00:00.000Z Warning line 1\n");

    let r = admin.http.get(format!("{}{EXPORT}?format=parquet", h.base)).send().await.unwrap();
    let file = r.bytes().await.unwrap();
    assert!(file.starts_with(b"PAR1") && file.ends_with(b"PAR1"));
    let (_, log) = admin.get("/api/v1/audit?action=analytics.logs.export").await;
    assert_eq!(log.as_array().map(Vec::len), Some(2), "{log}");
    assert_eq!(log[1]["details"], json!({ "format": "txt", "scope": { "kind": "service", "id": service } }), "{log}");

    let (_, log) = admin.get("/api/v1/audit?action=analytics.query.delete_rows").await;
    assert_eq!(log.as_array().map(Vec::len), Some(1), "only the confirmed one: {log}");
    assert_eq!((&log[0]["details"]["sql"], &log[0]["details"]["rows"]), (&json!(delete), &json!(2)), "{log}");
    h.app.stop().await;
}
