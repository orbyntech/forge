//! Enrolment tokens, revoke, remove, rename and node commands: the answers
//! for each refusal, status and body, pinned before the logic moved into
//! `forge-nodes`.

use forge_core::model::{AgentStatus, NodeRole};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::api_authz::nodes::test_node;
use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start, user_with_role};

/// The problem body the API answers a refusal with.
fn problem(status: StatusCode, code: &str, detail: &str) -> Value {
    json!({
        "type": format!("https://docs.orbyn.dev/errors/{code}"),
        "title": code,
        "status": status.as_u16(),
        "detail": detail,
    })
}

#[tokio::test]
async fn enrolment_tokens_answer_as_before() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // Unknown environments and clusters are 404s.
    let (s, e) =
        admin.post("/api/v1/enrollment-tokens", json!({ "environment_id": forge_core::EnvironmentId::new() })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    let (s, e) = admin.post("/api/v1/enrollment-tokens", json!({ "cluster_id": forge_core::ClusterId::new() })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");

    // A token answers with its id, the secret once, the expiry and the
    // commands, which prompt for the token instead of embedding it.
    let (s, t) = admin.post("/api/v1/enrollment-tokens", json!({ "ttl_minutes": 5, "hostname": " web-1 " })).await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    let mut keys: Vec<&str> = t.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["expires_at", "id", "install", "token"]);
    let linux = t["install"]["linux"].as_str().unwrap();
    assert!(linux.starts_with("printf 'Enrollment token: '; stty -echo; read -r FORGE_ENROLL_TOKEN; stty echo; echo; export FORGE_ENROLL_TOKEN; forge-agent enroll --server "), "{linux}");
    assert!(linux.ends_with("; unset FORGE_ENROLL_TOKEN"), "{linux}");
    let windows = t["install"]["windows"].as_str().unwrap();
    assert!(windows.starts_with("$t = Read-Host 'Enrollment token' -AsSecureString; "), "{windows}");
    assert!(windows.ends_with("/install.ps1 | iex"), "{windows}");
    assert!(!linux.contains(t["token"].as_str().unwrap()) && !windows.contains(t["token"].as_str().unwrap()));
}

#[tokio::test]
async fn unused_enrolment_tokens_are_listed_and_revoked() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, t) = admin.post("/api/v1/enrollment-tokens", json!({ "ttl_minutes": 5, "hostname": "web-2" })).await;
    let id = t["id"].as_str().unwrap().to_owned();

    // Listed with its target, never with the secret or its hash.
    let (s, list) = admin.get("/api/v1/enrollment-tokens").await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let row = list.as_array().unwrap().iter().find(|r| r["id"] == id.as_str()).unwrap().clone();
    assert_eq!(row["hostname"], "web-2");
    assert!(row.get("token").is_none() && row.get("token_hash").is_none(), "{row}");

    // Someone without `server.enroll` sees none and cannot revoke.
    let scope = format!("workspace:{}", h.default_org);
    let dev = user_with_role(&h, &admin, "dev-tokens@example.com", "developer", &scope).await;
    assert_eq!(dev.get("/api/v1/enrollment-tokens").await.1, json!([]));
    let path = format!("/api/v1/enrollment-tokens/{id}");
    assert_eq!(dev.call(Method::DELETE, &path, None).await.0, StatusCode::FORBIDDEN);

    // Revoked: gone from the list; a second revoke conflicts; unknown is 404.
    assert_eq!(admin.call(Method::DELETE, &path, None).await.0, StatusCode::NO_CONTENT);
    let (_, list) = admin.get("/api/v1/enrollment-tokens").await;
    assert!(list.as_array().unwrap().iter().all(|r| r["id"] != id.as_str()), "{list}");
    assert_eq!(admin.call(Method::DELETE, &path, None).await.0, StatusCode::CONFLICT);
    assert_eq!(admin.call(Method::DELETE, "/api/v1/enrollment-tokens/nope", None).await.0, StatusCode::NOT_FOUND);

    // The revocation is audited with the token id.
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    assert!(audit.to_string().contains("server.enrollment_token.revoke") && audit.to_string().contains(&id));
}

#[tokio::test]
async fn node_refusals_answer_as_before() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let bad = |detail: &str| problem(StatusCode::BAD_REQUEST, "bad_request", detail);
    let n = test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Online);
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &n).await.unwrap();
    let control = test_node(&h, "cp-1", NodeRole::Control, AgentStatus::Online);
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &control).await.unwrap();

    // Rename.
    let (s, e) = admin.put(&format!("/api/v1/servers/{}/name", n.id), json!({ "name": "x".repeat(64) })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("node names are at most 63 characters, without control characters"));

    // Revoke and remove: the hostname, then the second factor.
    let revoke = format!("/api/v1/servers/{}/revoke", n.id);
    let (s, e) = admin.post(&revoke, json!({ "confirm_hostname": "db-2" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("type the node's hostname exactly to confirm"));
    let (s, e) = admin.post(&revoke, json!({ "confirm_hostname": "db-1" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    assert_eq!(
        e,
        problem(
            StatusCode::FORBIDDEN,
            "step_up_required",
            "set up an authenticator app in Profile → Password & security (/profile/security) before revoking or removing a node"
        )
    );
    let (s, e) = admin
        .call(Method::DELETE, &format!("/api/v1/servers/{}", control.id), Some(json!({ "confirm_hostname": "cp-1" })))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, problem(StatusCode::CONFLICT, "conflict", "the control node cannot be removed"));

    // Commands.
    let command = format!("/api/v1/servers/{}/commands", n.id);
    let spec = |tls: &str| {
        json!({ "name": "x", "domains": ["x.example.com"], "upstreams": ["192.0.2.5:80"], "tls": tls,
            "cert_id": forge_core::CertificateId::new() })
    };
    let uploaded = json!({ "command": { "type": "site", "action": "apply", "spec": spec("uploaded") } });
    let (s, e) = admin.post(&command, uploaded).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("uploaded certificates are sent by applying the endpoint, not as a command"));
    let (s, e) = admin
        .post(&command, json!({ "command": { "type": "site", "action": "clear_cache", "spec": spec("off") } }))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("use the endpoint's Logs and Clear cache instead of a command"));
    let (s, e) = admin.post(&command, json!({ "command": { "type": "no-such-command" } })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let unknown = format!("/api/v1/servers/{}/commands", forge_core::ServerId::new());
    let (s, e) = admin.post(&unknown, json!({ "command": { "type": "ping" } })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(StatusCode::NOT_FOUND, "not_found", "server not found"));
}
