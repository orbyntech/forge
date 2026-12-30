//! The main data store (D-358): platform readers see the figures; clearing
//! and compacting need MFA, are audited, and refuse recent history.

use reqwest::StatusCode;
use serde_json::json;

use crate::common::*;

const PATH: &str = "/api/v1/server/datastore";

#[tokio::test]
async fn old_history_is_cleared_with_mfa_and_audited() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    let (s, v) = admin.get(PATH).await;
    assert_eq!((s, v["engine"].as_str()), (StatusCode::OK, Some("sqlite")), "{v}");
    let area = |name: &str| v["areas"].as_array().unwrap().iter().find(|a| a["area"] == name).cloned().unwrap();
    assert_eq!(area("jobs")["clear_min_days"], 7);
    assert_eq!(area("activity")["keep_days"], 14);

    for kept in ["audit_log", "command_log", "configuration"] {
        assert!(area(kept)["clear_min_days"].is_null(), "{kept}");
    }

    // A finished job of long ago and one of today.
    for (id, at) in [("old", 1_000), ("today", h.app.state.clock.now().0)] {
        sqlx::query(
            "INSERT INTO jobs (id, kind, resource, principal, payload, state, status, max_attempts, next_run_at,
                               created_at, updated_at)
             VALUES ($1, 'k', 'r', 'p', '{}', '{}', 'succeeded', 1, 0, $2, $2)",
        )
        .bind(id)
        .bind(at)
        .execute(h.app.state.store.pool())
        .await
        .unwrap();
    }

    let (s, v) = admin.get(&format!("{PATH}/history?what=jobs&older_than_days=30")).await;
    assert_eq!((s, &v["entries"]), (StatusCode::OK, &json!(1)), "{v}");

    // Without MFA nothing changes.
    let clear = json!({ "what": "jobs", "older_than_days": 30 });

    for (path, body) in [("clear", clear.clone()), ("compact", json!({}))] {
        let (s, e) = admin.post(&format!("{PATH}/{path}"), body).await;
        assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{path}: {e}");
    }

    step_up(&mut admin).await;

    // Recent history and the audit log cannot be asked for.
    let (s, e) = admin.post(&format!("{PATH}/clear"), json!({ "what": "jobs", "older_than_days": 1 })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let (s, e) = admin.post(&format!("{PATH}/clear"), json!({ "what": "audit_log", "older_than_days": 30 })).await;
    assert!(s.is_client_error(), "{e}");

    let (s, v) = admin.post(&format!("{PATH}/clear"), clear).await;
    assert_eq!((s, &v["removed"], &v["more"]), (StatusCode::OK, &json!(1), &json!(false)), "{v}");
    let (_, v) = admin.get(&format!("{PATH}/history?what=jobs&older_than_days=30")).await;
    assert_eq!(v["entries"], 0);

    let (s, v) = admin.post(&format!("{PATH}/compact"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["after_bytes"].as_u64().unwrap() > 0, "{v}");

    let (_, log) = admin.get("/api/v1/audit?action=server.datastore.clear").await;
    let log = log.as_array().unwrap();
    let done = log.iter().find(|e| e["outcome"] == "success").unwrap();
    assert_eq!((&done["details"]["what"], &done["details"]["removed"]), (&json!("jobs"), &json!(1)), "{done}");
    assert!(log.iter().any(|e| e["outcome"] == "denied"), "{log:?}");
    let (_, log) = admin.get("/api/v1/audit?action=server.datastore.compact").await;
    assert!(log.as_array().unwrap().iter().any(|e| e["outcome"] == "success"), "{log}");
}

#[tokio::test]
async fn workspace_roles_do_not_see_the_data_store() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let op = user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{}", h.default_org)).await;

    assert_eq!(op.get(PATH).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.get(&format!("{PATH}/history?what=jobs&older_than_days=30")).await.0, StatusCode::FORBIDDEN);
}
