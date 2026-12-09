//! Agent updates and rollouts: the answers for each refusal, status and
//! body, pinned before the logic moved into `forge_nodes::agent_updates`.

use forge_core::model::{AgentStatus, NodeRole};
use forge_core::ports::{JobRepository, ServerRepository};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::api_authz::test_node;
use crate::common::{ADMIN_EMAIL, Client, Harness, PASSWORD, start, step_up, user_with_role};

/// The problem body the API answers a refusal with.
fn problem(status: StatusCode, code: &str, detail: &str) -> Value {
    json!({
        "type": format!("https://docs.orbyn.dev/errors/{code}"),
        "title": code,
        "status": status.as_u16(),
        "detail": detail,
    })
}

/// An outdated Linux node, written straight to the store.
async fn node(h: &Harness, name: &str, status: AgentStatus) -> forge_core::model::Server {
    let mut n = test_node(h, name, NodeRole::Worker, status);
    n.agent_version = "0.0.1-old".into();
    h.app.state.store.create_server(&n).await.unwrap();

    n
}

/// A queued job that never runs (dated in the future).
async fn queued(h: &Harness, kind: &str, resource: forge_core::EntityRef, payload: Value) -> forge_core::model::Job {
    let job = forge_core::model::NewJob {
        kind: kind.into(),
        workspace_id: None,
        resource,
        principal: forge_core::Principal::User(forge_core::UserId::new()),
        context: forge_core::AuthzContext::default(),
        idempotency_key: Some(format!("{kind}:pinned")),
        payload,
        max_attempts: 1,
    };

    h.app.state.store.insert_job(job, forge_core::Timestamp(i64::MAX / 2)).await.unwrap().0
}

#[tokio::test]
async fn rollout_refusals_answer_as_before() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // Nothing outdated and eligible: nothing to do.
    let (s, e) = admin.post("/api/v1/agents/rollouts", json!({ "batch": 1 })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, problem(s, "conflict", "no outdated online Linux node to update"));

    let a = node(&h, "pin-a", AgentStatus::Online).await;
    let b = node(&h, "pin-b", AgentStatus::Online).await;

    // Without MFA every node is refused, and the answer counts them.
    let (s, e) = admin.post("/api/v1/agents/rollouts", json!({ "server_ids": [a.id, b.id], "batch": 1 })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    let detail = "server.command needs an MFA-verified sign-in (2 of 2 nodes refused)";
    assert_eq!(e, problem(s, "step_up_required", detail));
    step_up(&mut admin).await;

    let too_many: Vec<forge_core::ServerId> = (0..501).map(|_| a.id).collect();
    let cases = [
        (json!({ "server_ids": too_many, "batch": 1 }), "at most 500 nodes per rollout"),
        (json!({ "server_ids": [a.id], "batch": 0 }), "batch: 1 to 100 nodes"),
        (json!({ "server_ids": [a.id], "batch": 101 }), "batch: 1 to 100 nodes"),
    ];

    for (body, detail) in cases {
        let (s, e) = admin.post("/api/v1/agents/rollouts", body).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
        assert_eq!(e, problem(s, "bad_request", detail));
    }

    // A node nobody can see is refused by the authorizer.
    let unknown = forge_core::ServerId::new();
    let (s, e) = admin.post("/api/v1/agents/rollouts", json!({ "server_ids": [unknown, a.id], "batch": 1 })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(s, "not_found", &format!("server {unknown} (1 of 2 nodes refused)")));

    // Another rollout queued: refused, naming it.
    let other = queued(&h, "agent.rollout", forge_core::EntityRef::platform(), json!({})).await;
    let (s, e) = admin.post("/api/v1/agents/rollouts", json!({ "server_ids": [a.id], "batch": 1 })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let detail = format!("rollout {} is still queued or running: wait for it to finish or cancel it", other.id);
    assert_eq!(e, problem(s, "conflict", &detail));

    // Each refusal is audited as a denied rollout.
    let (_, log) = admin.get("/api/v1/audit?action=agent.rollout").await;
    let denied = log.as_array().unwrap().iter().filter(|e| e["outcome"] == "denied").count();
    assert_eq!(denied, 7, "{log}");
}

#[tokio::test]
async fn auto_update_refusals_answer_as_before() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let path = "/api/v1/agents/auto-update";
    let on = json!({ "enabled": true, "days": ["sat"], "start": "02:00", "end": "05:00", "batch": 2 });

    let (s, e) = admin.call(Method::PUT, path, Some(on.clone())).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    let detail = "changing automatic agent updates needs an MFA-verified session";
    assert_eq!(e, problem(s, "step_up_required", detail));
    step_up(&mut admin).await;

    let with = |k: &str, v: Value| {
        let mut b = on.clone();
        b[k] = v;
        b
    };
    let cases = [
        (with("start", json!("2:00")), "start and end: HH:MM (UTC)"),
        (with("end", json!("24:00")), "start and end: HH:MM (UTC)"),
        (with("end", json!("02:00")), "the window needs a length: start and end differ"),
        (with("days", json!(["sat", "someday"])), "unknown day `someday`: mon, tue, wed, thu, fri, sat or sun"),
        (with("batch", json!(0)), "batch: 1 to 100 nodes"),
        (with("batch", json!(101)), "batch: 1 to 100 nodes"),
    ];

    for (body, detail) in cases {
        let (s, e) = admin.call(Method::PUT, path, Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
        assert_eq!(e, problem(s, "bad_request", detail));
    }

    // Days are trimmed and lower-cased before the check.
    let (s, a) = admin.call(Method::PUT, path, Some(with("days", json!([" SAT "])))).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    assert_eq!(a["days"], json!(["sat"]));

    // An operator of a workspace may not change the platform-wide setting.
    let mut op =
        user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{}", h.default_org)).await;
    step_up(&mut op).await;
    let (s, e) = op.call(Method::PUT, path, Some(on)).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    assert_eq!(e, problem(s, "forbidden", "system.update on platform:root"));
}

#[tokio::test]
async fn single_and_many_update_refusals_answer_as_before() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let a = node(&h, "one-a", AgentStatus::Online).await;
    let gone = node(&h, "one-gone", AgentStatus::Revoked).await;
    let one = |id: forge_core::ServerId| format!("/api/v1/servers/{id}/agent/update");

    // Without MFA: the authorizer's answer.
    let (s, no_mfa) = admin.post(&one(a.id), json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{no_mfa}");
    assert_eq!(no_mfa, problem(s, "step_up_required", "server.command needs an MFA-verified sign-in"));

    // The same refusal, per node, in a batch.
    let (s, r) = admin.post("/api/v1/agents/update", json!({ "server_ids": [a.id] })).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    assert_eq!(r["jobs"], json!([]));
    assert_eq!(r["refused"], json!([{ "server_id": a.id, "error": no_mfa["detail"] }]));
    step_up(&mut admin).await;

    let (s, e) = admin.post(&one(gone.id), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, problem(s, "conflict", "the node is revoked"));

    let unknown = forge_core::ServerId::new();
    let (s, e) = admin.post(&one(unknown), json!({})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(s, "not_found", &format!("server {unknown}")));

    // Another update of the node in flight under a different key.
    let other = queued(&h, "agent.update", forge_core::EntityRef::server(a.id), json!({ "server_id": a.id })).await;
    let (s, e) = admin.post(&one(a.id), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let busy = format!("another update of this node is queued or running (job {})", other.id);
    assert_eq!(e, problem(s, "conflict", &busy));
    let (_, log) = admin.get("/api/v1/audit?action=agent.update").await;
    assert!(
        log.as_array().unwrap().iter().any(|e| e["outcome"] == "denied" && e["details"]["reason"] == busy.as_str()),
        "{log}"
    );

    let too_many: Vec<forge_core::ServerId> = (0..501).map(|_| a.id).collect();
    let (s, e) = admin.post("/api/v1/agents/update", json!({ "server_ids": too_many })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, problem(s, "bad_request", "at most 500 nodes per request"));

    // A batch answers each node's refusal and the target version.
    let (s, r) = admin.post("/api/v1/agents/update", json!({ "server_ids": [a.id, gone.id] })).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let (_, v) = admin.get("/api/v1/agents/versions").await;
    assert_eq!(
        r,
        json!({
            "target": v["target"],
            "jobs": [],
            "refused": [
                { "server_id": a.id, "error": busy },
                { "server_id": gone.id, "error": "the node is revoked" },
            ],
        })
    );
    h.app.state.store.cancel_job(other.id, forge_core::Timestamp(0)).await.unwrap();
}
