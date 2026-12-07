//! Clusters, node onboarding, the installer, terminals and node records.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn clusters_crud_and_scoping() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = &h.default_org;
    let (s, c) = admin.post("/api/v1/clusters", json!({"name": "edge-eu", "description": "EU edge"})).await;
    assert_eq!(s, StatusCode::CREATED, "{c}");
    let id = c["id"].as_str().unwrap().to_owned();
    let (_, list) = admin.get("/api/v1/clusters").await;
    assert_eq!(list[0]["name"], "edge-eu");
    assert_eq!(list[0]["node_count"], 0);

    let viewer = user_with_role(&h, &admin, "v@example.com", "customer", &format!("workspace:{ws}")).await;
    assert_eq!(viewer.get(&format!("/api/v1/clusters/{id}")).await.0, StatusCode::OK);
    assert_eq!(viewer.post("/api/v1/clusters", json!({"name": "x"})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(viewer.call(Method::DELETE, &format!("/api/v1/clusters/{id}"), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(admin.post("/api/v1/clusters", json!({"name": "bad/name"})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(admin.call(Method::DELETE, &format!("/api/v1/clusters/{id}"), None).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn node_onboarding_requires_an_mfa_session() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await; // password-only session
    let (s, _) = admin.post("/api/v1/nodes/probe", json!({"host": "127.0.0.1", "port": 22})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "probe must require step-up MFA");
    let (s, _) = admin
        .post(
            "/api/v1/nodes/onboard",
            json!({"host": "127.0.0.1", "username": "ops", "host_key_fingerprint": "SHA256:x",
                   "auth": {"type": "password", "password": "secret-value"}}),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Nothing was written to the vault.
    let (_, secrets) = admin.get("/api/v1/secrets").await;
    assert_eq!(secrets, json!([]));
}

#[tokio::test]
async fn installer_is_public_and_contains_no_secrets() {
    let h = start().await;
    let c = Client::anonymous(&h.base);
    let (s, body) = c.get("/install.sh").await;
    assert_eq!(s, StatusCode::OK);
    let script = body.as_str().unwrap();
    assert!(script.starts_with("#!/bin/sh"));
    assert!(script.contains("FORGE_ENROLL_TOKEN:?"), "manual installer must not embed a token");

    // An empty `?hostname=` is no override (it used to become `--hostname ''`).
    let (_, empty) = c.get("/install.sh?hostname=").await;
    assert!(!empty.as_str().unwrap().contains("--hostname"), "an empty hostname adds no flag");
    let (_, named) = c.get("/install.sh?hostname=web-1").await;
    assert!(named.as_str().unwrap().contains("--hostname 'web-1'"));
    assert_eq!(c.get("/agent/download/linux/x86_64/../../etc/passwd").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn terminal_requires_mfa_and_a_valid_login() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let upgrade = |path: &str| {
        admin
            .http
            .get(format!("{}{path}", h.base))
            .header("Connection", "Upgrade")
            .header("Upgrade", "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ==")
    };
    let id = forge_core::ServerId::new();
    let server = forge_core::model::Server {
        id,
        workspace_id: h.default_org.parse().unwrap(),
        environment_id: None,
        cluster_id: None,
        role: forge_core::model::NodeRole::Worker,
        display_name: None,
        hostname: "web-1".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: forge_core::model::AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: forge_core::Timestamp(0),
    };
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &server).await.unwrap();
    let s = upgrade(&format!("/api/v1/servers/{id}/terminal?login=forgeops")).send().await.unwrap().status();
    assert_eq!(s, StatusCode::FORBIDDEN, "terminal.open is MFA-guarded");
    let (s, e) = admin.get(&format!("/api/v1/servers/{id}/terminal/check?login=forgeops")).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "the preflight runs the same checks: {e}");
    assert_eq!(e["title"], "step_up_required");
    let s = upgrade(&format!("/api/v1/servers/{id}/terminal?login=-oProxyCommand")).send().await.unwrap().status();
    assert_eq!(s, StatusCode::BAD_REQUEST, "option-like logins are rejected before anything else");
    let s = upgrade(&format!("/api/v1/servers/{id}/terminal?login=forgeops"))
        .header("Origin", "https://evil.example")
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(s, StatusCode::FORBIDDEN, "foreign origins are refused");

    let (s, ca) = admin.get("/api/v1/ssh/ca").await;
    assert_eq!(s, StatusCode::OK);
    assert!(ca["public_key"].as_str().unwrap().starts_with("ssh-ed25519 "));
}

pub(crate) fn test_node(
    h: &Harness,
    hostname: &str,
    role: forge_core::model::NodeRole,
    status: forge_core::model::AgentStatus,
) -> forge_core::model::Server {
    forge_core::model::Server {
        id: forge_core::ServerId::new(),
        workspace_id: h.default_org.parse().unwrap(),
        environment_id: None,
        cluster_id: None,
        role,
        display_name: None,
        hostname: hostname.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: forge_core::Timestamp(0),
    }
}

#[tokio::test]
async fn node_metrics_and_connectivity() {
    use forge_core::model::{AgentStatus, NodeRole};
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let control = test_node(&h, "cp", NodeRole::Control, AgentStatus::Online);
    let worker = test_node(&h, "w1", NodeRole::Worker, AgentStatus::Offline);

    for s in [&control, &worker] {
        forge_core::ports::ServerRepository::create_server(&h.app.state.store, s).await.unwrap();
    }

    let m = forge_proto::messages::NodeMetrics {
        cpu_percent: 12.5,
        mem_total_bytes: 100,
        mem_used_bytes: 40,
        ..Default::default()
    };
    h.app.state.telemetry.record(worker.id, forge_server::metrics::Sample::from_wire(forge_core::Timestamp(1_000), &m));

    let (s, r) = admin.get(&format!("/api/v1/servers/{}/metrics?since=0", worker.id)).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["samples"][0]["cpu"], json!(12.5));
    assert!(h.app.state.telemetry.is_watched(worker.id), "viewing metrics speeds up the agent");
    let (_, r) = admin.get(&format!("/api/v1/servers/{}/metrics?since=1000", worker.id)).await;
    assert_eq!(r["samples"], json!([]), "incremental polling");
    let (_, latest) = admin.get("/api/v1/metrics/latest").await;
    assert_eq!(latest[worker.id.to_string()]["mem_used"], json!(40));

    // The control node is a peer of every node.
    let (s, c) = admin.get(&format!("/api/v1/servers/{}/connectivity", worker.id)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(c["peers"][0]["hostname"], "cp");
    let (s, _) = admin.post(&format!("/api/v1/servers/{}/connectivity", worker.id), json!({"count": 2})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "offline agents cannot run checks");

    let anon = reqwest::Client::new();
    let s = anon.get(format!("{}/api/v1/servers/{}/metrics", h.base, worker.id)).send().await.unwrap().status();
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn revoking_needs_the_hostname_and_renaming_keeps_it() {
    use forge_core::model::{AgentStatus, NodeRole};
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let n = test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Online);
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &n).await.unwrap();

    let (s, r) = admin.put(&format!("/api/v1/servers/{}/name", n.id), json!({"name": "Primary database"})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!((r["display_name"].as_str(), r["hostname"].as_str()), (Some("Primary database"), Some("db-1")));
    let (s, _) = admin.put(&format!("/api/v1/servers/{}/name", n.id), json!({"name": "x\u{7}"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let path = format!("/api/v1/servers/{}/revoke", n.id);
    assert_eq!(admin.post(&path, json!({})).await.0, StatusCode::BAD_REQUEST, "confirmation required");
    assert_eq!(
        admin.post(&path, json!({"confirm_hostname": "Primary database"})).await.0,
        StatusCode::BAD_REQUEST,
        "the machine hostname, not the label"
    );
    assert_eq!(admin.post(&path, json!({"confirm_hostname": "db-1"})).await.0, StatusCode::NO_CONTENT);
    let (_, audit) = admin.get("/api/v1/audit?limit=50").await;
    let actions: Vec<(&str, &str)> = audit
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["action"].as_str().unwrap(), e["outcome"].as_str().unwrap()))
        .collect();
    assert!(
        actions.contains(&("server.revoke", "denied"))
            && actions.contains(&("server.revoke", "success"))
            && actions.contains(&("server.rename", "success")),
        "{actions:?}"
    );
}

#[tokio::test]
async fn revoking_or_removing_a_node_needs_an_authenticator_code_and_is_throttled() {
    use forge_core::model::{AgentStatus, NodeRole};
    use forge_identity::totp;

    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let now = || {
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
    };
    let code = |secret: &[u8], at: i64| format!("{:06}", totp::code_at(secret, at));

    // An authenticator, confirmed with this step's code; the next step's
    // code is the one valid code left for the revoke below.
    clear_of_step_boundary().await;
    let (_, t) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();
    let (s, b) = admin
        .post(
            "/api/v1/auth/totp/confirm",
            json!({"password": PASSWORD, "secret": t["secret"], "code": code(&secret, now())}),
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{b}");
    let next = code(&secret, now() + 30);

    let (a, b) = (
        test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Online),
        test_node(&h, "db-2", NodeRole::Worker, AgentStatus::Online),
    );
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &a).await.unwrap();
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &b).await.unwrap();
    let revoke_a = format!("/api/v1/servers/{}/revoke", a.id);

    // No code and a wrong code are refused; the right one revokes and resets
    // the count.
    assert_eq!(admin.post(&revoke_a, json!({"confirm_hostname": "db-1"})).await.0, StatusCode::FORBIDDEN);
    let (s, _) = admin.post(&revoke_a, json!({"confirm_hostname": "db-1", "totp_code": "000000"})).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, e) = admin.post(&revoke_a, json!({"confirm_hostname": "db-1", "totp_code": next})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");

    // Ten wrong codes for the other node, each refused as wrong...
    let revoke_b = format!("/api/v1/servers/{}/revoke", b.id);

    for _ in 0..10 {
        let (s, _) = admin.post(&revoke_b, json!({"confirm_hostname": "db-2", "totp_code": "000000"})).await;
        assert_eq!(s, StatusCode::FORBIDDEN);
    }

    // ...then every attempt is throttled: revoke, remove, and step-up, which
    // shares the count.
    let (s, _) = admin.post(&revoke_b, json!({"confirm_hostname": "db-2", "totp_code": "000000"})).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    let body = json!({"confirm_hostname": "db-2", "totp_code": "000000"});
    let (s, _) = admin.call(Method::DELETE, &format!("/api/v1/servers/{}", b.id), Some(body)).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(admin.post("/api/v1/auth/step-up", json!({"code": "000000"})).await.0, StatusCode::TOO_MANY_REQUESTS);

    let (_, node) = admin.get(&format!("/api/v1/servers/{}", b.id)).await;
    assert_eq!(node["status"], "online", "nothing was revoked: {node}");

    // Wrong codes are audited as denied; a throttled attempt is not.
    let (_, audit) = admin.get("/api/v1/audit?action=server.&limit=100").await;
    let denied: Vec<(&str, &str)> = audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied")
        .map(|e| (e["action"].as_str().unwrap(), e["details"]["reason"].as_str().unwrap_or_default()))
        .collect();
    assert_eq!(denied.len(), 12, "{denied:?}");
    assert!(denied.iter().all(|d| *d == ("server.revoke", "invalid MFA code")), "{denied:?}");
}
