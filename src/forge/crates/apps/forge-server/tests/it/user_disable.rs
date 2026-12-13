//! Disabling a person (D-284): it needs an MFA-verified session, stops their
//! jobs, API keys and the tokens of service accounts they own at once, and
//! retries follow the per-kind and ownership rules. Also the session list's
//! refusal of API keys and the jobs cursor.

use std::time::Duration;

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

async fn user_id(c: &Client) -> String {
    let (_, me) = c.get("/api/v1/me").await;

    me["user"]["id"].as_str().unwrap().to_owned()
}

fn bearer(base: &str, secret: &serde_json::Value) -> Client {
    let mut c = Client::anonymous(base);
    c.bearer = secret.as_str().map(str::to_owned);

    c
}

/// A diagnostics job that sleeps a minute per step: it stays running.
async fn long_job(c: &Client, ws: &str) -> String {
    let body =
        json!({ "kind": "diagnostics.sleep", "resource": format!("workspace:{ws}"), "payload": { "step_ms": 60000 } });
    let (s, job) = c.post("/api/v1/jobs", body).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{job}");

    job["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn disabling_a_person_needs_mfa_and_stops_their_jobs_keys_and_service_accounts() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = h.default_org.clone();
    let op = user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{ws}")).await;
    let op_id = user_id(&op).await;

    // An API key cannot list or end its owner's sessions; the session can.
    let (s, key) = op.post("/api/v1/api-keys", json!({ "name": "cli", "expires_days": 1 })).await;
    assert_eq!(s, StatusCode::CREATED, "{key}");
    let with_key = bearer(&h.base, &key["secret"]);
    let (s, b) = with_key.get("/api/v1/me/sessions").await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    assert_eq!(with_key.call(Method::DELETE, "/api/v1/me/sessions/abc", None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(op.get("/api/v1/me/sessions").await.0, StatusCode::OK);

    let job = long_job(&op, &ws).await;
    let user_url = format!("/api/v1/users/{op_id}");

    // Without a step-up the disable is refused, and nothing changes.
    let (s, b) = admin.call(Method::PATCH, &user_url, Some(json!({ "disabled": true }))).await;
    assert_eq!((s, b["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{b}");
    assert_eq!(with_key.get("/api/v1/me").await.0, StatusCode::OK);

    // A service account the operator owns, with a working token.
    step_up(&mut admin).await;
    let (s, sa) = admin.post("/api/v1/service-accounts", json!({ "name": "ci-bot", "owner": "op@example.com" })).await;
    assert_eq!(s, StatusCode::CREATED, "{sa}");
    let sa_id = sa["id"].as_str().unwrap();
    let (s, t) = admin.post(&format!("/api/v1/service-accounts/{sa_id}/tokens"), json!({ "name": "t" })).await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    let bot = bearer(&h.base, &t["secret"]);
    assert_eq!(bot.get("/api/v1/me").await.0, StatusCode::OK);

    // Disabled: the running job is cancelled, the key, the session and the
    // owned service account's token stop working.
    let (s, b) = admin.call(Method::PATCH, &user_url, Some(json!({ "disabled": true }))).await;
    assert_eq!((s, b["disabled"].as_bool()), (StatusCode::OK, Some(true)), "{b}");
    assert_eq!(wait_job(&admin, &job, Duration::from_secs(20)).await["status"], "cancelled");
    assert_eq!(with_key.get("/api/v1/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(op.get("/api/v1/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(bot.get("/api/v1/me").await.0, StatusCode::UNAUTHORIZED, "the owner is disabled");

    // The disable is audited with what it ended.
    let (_, audit) = admin.get("/api/v1/audit?action=user.disable").await;
    let entries = audit["entries"].as_array().or_else(|| audit.as_array()).cloned().unwrap_or_default();
    assert!(entries.iter().any(|e| e["details"]["jobs_cancelled"] == json!(1)), "{audit}");

    // Enabled again: the service account's token works again.
    let (s, _) = admin.call(Method::PATCH, &user_url, Some(json!({ "disabled": false }))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(bot.get("/api/v1/me").await.0, StatusCode::OK);
}

#[tokio::test]
async fn retries_follow_ownership_and_the_jobs_cursor_is_tie_safe() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = h.default_org.clone();
    let op = user_with_role(&h, &admin, "op2@example.com", "operator", &format!("workspace:{ws}")).await;

    let job = long_job(&admin, &ws).await;
    assert_eq!(admin.post(&format!("/api/v1/jobs/{job}/cancel"), json!({})).await.0, StatusCode::NO_CONTENT);

    // Someone else's job needs workspace.manage; your own needs job.retry.
    let (s, b) = op.post(&format!("/api/v1/jobs/{job}/retry"), json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{b}");
    let (s, again) = admin.post(&format!("/api/v1/jobs/{job}/retry"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{again}");
    let again_id = again["id"].as_str().unwrap();
    assert_eq!(admin.post(&format!("/api/v1/jobs/{again_id}/cancel"), json!({})).await.0, StatusCode::NO_CONTENT);

    // The cursor: `<created_at>:<id>` of the last row, or a plain time.
    assert_eq!(admin.get("/api/v1/jobs?before=1:nope").await.0, StatusCode::BAD_REQUEST);
    let (_, first) = admin.get("/api/v1/jobs?limit=1").await;
    let row = &first[0];
    let cursor = format!("{}:{}", row["created_at"], row["id"].as_str().unwrap());
    let (s, rest) = admin.get(&format!("/api/v1/jobs?before={cursor}")).await;
    assert_eq!(s, StatusCode::OK, "{rest}");
    let ids: Vec<&str> = rest.as_array().unwrap().iter().filter_map(|j| j["id"].as_str()).collect();
    assert!(!ids.contains(&row["id"].as_str().unwrap()), "the cursor row is not repeated");
    assert!(ids.len() == 1, "the other job follows: {rest}");
}
