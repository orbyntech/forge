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
    h.app
        .state
        .telemetry
        .record(worker.id, forge_telemetry::metrics::Sample::from_wire(forge_core::Timestamp(1_000), &m));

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
async fn a_reported_hostname_is_shown_and_accepted_by_a_node_manager() {
    use forge_core::model::{AgentStatus, NodeRole};
    use forge_core::ports::ServerRepository;
    use forge_core::tags::FactsRepository;

    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let store = &h.app.state.store;
    let (n, other) = (
        test_node(&h, "lab-a", NodeRole::Worker, AgentStatus::Online),
        test_node(&h, "lab-b", NodeRole::Worker, AgentStatus::Online),
    );
    store.create_server(&n).await.unwrap();
    store.create_server(&other).await.unwrap();
    let ws = n.workspace_id;
    let viewer = user_with_role(&h, &admin, "v@example.com", "customer", &format!("workspace:{ws}")).await;
    let (node, path) = (format!("/api/v1/servers/{}", n.id), format!("/api/v1/servers/{}/hostname", n.id));
    let report = async |name: &str| {
        store.put_facts(n.id, &json!({ "hostname": name }), h.app.state.clock.now()).await.unwrap();
    };

    // The same name is no news, and there is nothing to accept.
    report("lab-a").await;
    assert!(admin.get(&node).await.1.get("reported_hostname").is_none());
    assert_eq!(admin.put(&path, json!({ "hostname": "lab-a" })).await.0, StatusCode::BAD_REQUEST);

    // Another node's name is shown but never taken over.
    report("lab-b").await;
    assert_eq!(admin.put(&path, json!({ "hostname": "lab-b" })).await.0, StatusCode::CONFLICT);

    report("lab-z").await;
    let (_, v) = admin.get(&node).await;
    assert_eq!((v["hostname"].as_str(), v["reported_hostname"].as_str()), (Some("lab-a"), Some("lab-z")));
    assert_eq!(viewer.put(&path, json!({ "hostname": "lab-z" })).await.0, StatusCode::FORBIDDEN);
    assert_eq!(admin.put(&path, json!({ "hostname": "made-up" })).await.0, StatusCode::CONFLICT);

    let (s, v) = admin.put(&path, json!({ "hostname": "lab-z" })).await;
    assert_eq!((s, v["hostname"].as_str()), (StatusCode::OK, Some("lab-z")), "{v}");
    let (_, v) = admin.get(&node).await;
    assert!(v.get("reported_hostname").is_none(), "{v}");

    let (_, audit) = admin.get("/api/v1/audit?action=server.hostname.accept").await;
    assert!(audit.to_string().contains("lab-z"), "{audit}");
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

    // The right hostname, with a code (MFA is required).
    let secret = enrol(&admin).await;
    let code = totp_code(&secret, unix_now() + 30);
    let (s, e) = admin.post(&path, json!({"confirm_hostname": "db-1", "totp_code": code})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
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

/// Unix seconds now (the server's clock is the system clock).
fn unix_now() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
}

fn totp_code(secret: &[u8], at: i64) -> String {
    format!("{:06}", forge_identity::totp::code_at(secret, at))
}

/// Enrols an authenticator for `c`'s user with this step's code, without
/// stepping up. The next step's code is still unused. Returns the secret.
async fn enrol(c: &Client) -> Vec<u8> {
    clear_of_step_boundary().await;
    let (_, t) = c.post("/api/v1/auth/totp", json!({})).await;
    let secret = forge_identity::totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();
    let body = json!({"password": PASSWORD, "secret": t["secret"], "code": totp_code(&secret, unix_now())});
    let (s, b) = c.post("/api/v1/auth/totp/confirm", body).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{b}");

    secret
}

/// Online nodes with these hostnames, created in the store.
async fn online_nodes(h: &Harness, names: &[&str]) -> Vec<forge_core::model::Server> {
    use forge_core::model::{AgentStatus, NodeRole};
    let mut out = Vec::new();

    for name in names {
        let n = test_node(h, name, NodeRole::Worker, AgentStatus::Online);
        forge_core::ports::ServerRepository::create_server(&h.app.state.store, &n).await.unwrap();
        out.push(n);
    }

    out
}

/// The `(action, reason)` of every denied `server.*` audit entry whose
/// reason is a wrong authenticator code.
async fn wrong_code_denials(c: &Client) -> Vec<String> {
    let (_, audit) = c.get("/api/v1/audit?action=server.&limit=200").await;

    audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied" && e["details"]["reason"] == "invalid MFA code")
        .map(|e| e["action"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn revoking_or_removing_a_node_needs_a_fresh_authenticator_code() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let secret = enrol(&admin).await;
    let next = totp_code(&secret, unix_now() + 30);
    let n = online_nodes(&h, &["db-1", "db-2"]).await;
    let (revoke_a, revoke_b) =
        (format!("/api/v1/servers/{}/revoke", n[0].id), format!("/api/v1/servers/{}/revoke", n[1].id));
    let wrong = |host: &str| json!({"confirm_hostname": host, "totp_code": "000000"});

    // No code and a wrong code are refused, on revoke and on remove.
    assert_eq!(admin.post(&revoke_a, json!({"confirm_hostname": "db-1"})).await.0, StatusCode::FORBIDDEN);
    let (s, e) = admin.post(&revoke_a, wrong("db-1")).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(e["title"], "forbidden", "{e}");
    assert_eq!(e["detail"], "a valid authenticator code is required to revoke or remove a node", "{e}");
    let (s, _) = admin.call(Method::DELETE, &format!("/api/v1/servers/{}", n[1].id), Some(wrong("db-2"))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // The right code revokes, and resets the count of wrong codes.
    let (s, e) = admin.post(&revoke_a, json!({"confirm_hostname": "db-1", "totp_code": next})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
    let (_, a) = admin.get(&format!("/api/v1/servers/{}", n[0].id)).await;
    assert_eq!(a["status"], "revoked", "{a}");

    // A code is used once: the same code again is a wrong code.
    let (s, _) = admin.post(&revoke_b, json!({"confirm_hostname": "db-2", "totp_code": next})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "a used code cannot be replayed");

    // After the reset, ten wrong codes in all (the replay and nine more) are
    // each refused as wrong, not throttled.
    for _ in 0..9 {
        assert_eq!(admin.post(&revoke_b, wrong("db-2")).await.0, StatusCode::FORBIDDEN);
    }

    let (_, b) = admin.get(&format!("/api/v1/servers/{}", n[1].id)).await;
    assert_eq!(b["status"], "online", "{b}");

    let mut denied = wrong_code_denials(&admin).await;
    denied.sort();
    let mut expected = vec!["server.revoke".to_owned(); 12];
    expected.insert(0, "server.remove".to_owned());
    assert_eq!(denied, expected);
}

#[tokio::test]
async fn after_ten_wrong_codes_even_the_right_code_is_refused_in_every_session() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let secret = enrol(&admin).await;
    let n = online_nodes(&h, &["db-1"]).await;
    let (revoke, remove) = (format!("/api/v1/servers/{}/revoke", n[0].id), format!("/api/v1/servers/{}", n[0].id));

    for _ in 0..10 {
        let (s, _) = admin.post(&revoke, json!({"confirm_hostname": "db-1", "totp_code": "000000"})).await;
        assert_eq!(s, StatusCode::FORBIDDEN);
    }

    // The throttle comes before the code is checked: an unused right code is
    // refused too, on revoke, on remove and on step-up (the same count).
    let right = json!({"confirm_hostname": "db-1", "totp_code": totp_code(&secret, unix_now() + 30)});
    let (s, e) = admin.post(&revoke, right.clone()).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(e["title"], "throttled", "{e}");
    assert_eq!(e["detail"], "too many attempts; try again in 15 minutes", "{e}");
    assert_eq!(admin.call(Method::DELETE, &remove, Some(right.clone())).await.0, StatusCode::TOO_MANY_REQUESTS);
    let (s, _) = admin.post("/api/v1/auth/step-up", json!({"code": totp_code(&secret, unix_now() + 30)})).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);

    // The count is per person, not per session: signing in again (which this
    // count does not block) does not clear it.
    let mut again = Client::anonymous(&h.base);
    let mut body = login_body(&h.base, ADMIN_EMAIL, PASSWORD).await;
    body["totp"] = json!(totp_code(&secret, unix_now() + 30));
    let (s, b) = again.post("/api/v1/auth/login", body).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    again.csrf = b["csrf_token"].as_str().map(str::to_owned);
    assert_eq!(again.post(&revoke, right).await.0, StatusCode::TOO_MANY_REQUESTS);

    let (_, node) = admin.get(&remove).await;
    assert_eq!(node["status"], "online", "nothing was revoked: {node}");
}

#[tokio::test]
async fn an_mfa_verified_session_still_needs_the_code_to_revoke() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let mut ops = user_with_role(&h, &admin, "ops@example.com", "platform_admin", "platform:root").await;
    step_up(&mut ops).await;
    let n = online_nodes(&h, &["db-1"]).await;

    let (s, e) = ops.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
}

#[tokio::test]
async fn with_mfa_not_required_no_code_is_asked() {
    let h = start_with(|c| c.security.require_mfa = false).await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    enrol(&admin).await;
    let n = online_nodes(&h, &["db-1"]).await;

    let (s, e) = admin.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
}

/// A token of a service account that may manage the default workspace's
/// nodes (`server.manage`), elevated or not, and the MFA-verified admin
/// session that made it.
async fn service_account_token(h: &Harness, elevated: bool) -> (Client, Client) {
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // Without MFA required there is nothing to step up to.
    if h.app.state.sign_in.mfa_policy.required() {
        step_up(&mut admin).await;
    }

    let (s, sa) = admin.post("/api/v1/service-accounts", json!({"name": "ci-nodes"})).await;
    assert_eq!(s, StatusCode::CREATED, "{sa}");
    let id = sa["id"].as_str().unwrap();
    let (_, p) =
        admin.post("/api/v1/access/profiles", json!({"name": "nodes", "actions": ["view", "server.manage"]})).await;
    let scope = format!("workspace:{}", h.default_org);
    let (s, a) =
        admin.post("/api/v1/access/assignments", json!({"user_id": id, "profile_id": p["id"], "scope": scope})).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");
    let (s, t) =
        admin.post(&format!("/api/v1/service-accounts/{id}/tokens"), json!({"name": "t", "elevated": elevated})).await;
    assert_eq!(s, StatusCode::CREATED, "{t}");
    let mut c = Client::anonymous(&h.base);
    c.bearer = t["secret"].as_str().map(str::to_owned);

    (admin, c)
}

#[tokio::test]
async fn a_service_account_needs_an_elevated_token_to_revoke_or_remove_a_node() {
    let h = start().await;
    let (admin, ci) = service_account_token(&h, false).await;
    let n = online_nodes(&h, &["db-1"]).await;
    let revoke = format!("/api/v1/servers/{}/revoke", n[0].id);

    // A normal token may read the node, but neither revoke nor remove it.
    let (s, _) = ci.get(&format!("/api/v1/servers/{}", n[0].id)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, e) = ci.post(&revoke, json!({"confirm_hostname": "db-1"})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    let (s, e) = ci
        .call(Method::DELETE, &format!("/api/v1/servers/{}", n[0].id), Some(json!({"confirm_hostname": "db-1"})))
        .await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    let (_, node) = admin.get(&format!("/api/v1/servers/{}", n[0].id)).await;
    assert_eq!(node["status"], "online", "{node}");

    // Both refusals are audited, with the reason.
    let (_, audit) = admin.get("/api/v1/audit?action=server.&limit=50").await;
    let mut denied: Vec<&str> = audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied" && e["details"]["reason"] == "an elevated token is required")
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    denied.sort_unstable();
    assert_eq!(denied, ["server.remove", "server.revoke"], "{audit}");
}

#[tokio::test]
async fn an_elevated_service_account_token_revokes_and_removes() {
    let h = start().await;
    let (_, ci) = service_account_token(&h, true).await;
    let n = online_nodes(&h, &["db-1", "db-2"]).await;

    let (s, e) = ci.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
    let (s, e) = ci
        .call(Method::DELETE, &format!("/api/v1/servers/{}", n[1].id), Some(json!({"confirm_hostname": "db-2"})))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
}

#[tokio::test]
async fn with_mfa_required_people_without_an_authenticator_cannot_revoke_or_remove() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let n = online_nodes(&h, &["db-1", "db-2"]).await;
    let (revoke, remove) = (format!("/api/v1/servers/{}/revoke", n[0].id), format!("/api/v1/servers/{}", n[1].id));

    // A console session of a person with no authenticator is refused, and
    // told to set one up.
    let (s, e) = admin.post(&revoke, json!({"confirm_hostname": "db-1"})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    assert!(e["detail"].as_str().unwrap_or_default().contains("authenticator"), "{e}");
    let (s, e) = admin.call(Method::DELETE, &remove, Some(json!({"confirm_hostname": "db-2"}))).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    // That person's normal API key is refused the same way.
    let (_, key) = admin.post("/api/v1/api-keys", json!({"name": "plain"})).await;
    let mut k = Client::anonymous(&h.base);
    k.bearer = key["secret"].as_str().map(str::to_owned);
    let (s, e) = k.post(&revoke, json!({"confirm_hostname": "db-1"})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    for node in &n {
        let (_, b) = admin.get(&format!("/api/v1/servers/{}", node.id)).await;
        assert_eq!(b["status"], "online", "nothing was revoked: {b}");
    }

    // Every refusal is audited, with the reason.
    let mut denied: Vec<String> = denials(&admin, "server.", "an authenticator is required")
        .await
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_owned())
        .collect();
    denied.sort();
    assert_eq!(denied, ["server.remove", "server.revoke", "server.revoke"]);

    // Once they set up an authenticator, a valid code revokes.
    let secret = enrol(&admin).await;
    let code = totp_code(&secret, unix_now() + 30);
    let (s, e) = admin.post(&revoke, json!({"confirm_hostname": "db-1", "totp_code": code})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
}

#[tokio::test]
async fn with_mfa_not_required_people_without_an_authenticator_revoke_as_before() {
    let h = start_with(|c| c.security.require_mfa = false).await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let n = online_nodes(&h, &["db-1", "db-2"]).await;

    // A console session: the hostname is the whole confirmation.
    let (s, e) = admin.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");

    // That person's normal API key: the same.
    let (_, key) = admin.post("/api/v1/api-keys", json!({"name": "plain"})).await;
    let mut k = Client::anonymous(&h.base);
    k.bearer = key["secret"].as_str().map(str::to_owned);
    let (s, e) = k
        .call(Method::DELETE, &format!("/api/v1/servers/{}", n[1].id), Some(json!({"confirm_hostname": "db-2"})))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
}

#[tokio::test]
async fn with_elevated_tokens_off_a_service_account_cannot_revoke() {
    let h = start_configured(|c| c.security.allow_elevated_tokens = false).await;
    let (_, ci) = service_account_token(&h, false).await;
    let n = online_nodes(&h, &["db-1"]).await;

    let (s, e) = ci.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
}

#[tokio::test]
async fn with_mfa_not_required_a_normal_service_account_token_revokes() {
    let h = start_with(|c| c.security.require_mfa = false).await;
    let (_, ci) = service_account_token(&h, false).await;
    let n = online_nodes(&h, &["db-1"]).await;

    let (s, e) = ci.post(&format!("/api/v1/servers/{}/revoke", n[0].id), json!({"confirm_hostname": "db-1"})).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
}

/// Denied audit entries for `action` (a prefix) whose reason is `reason`.
async fn denials(c: &Client, action: &str, reason: &str) -> Vec<serde_json::Value> {
    let (_, audit) = c.get(&format!("/api/v1/audit?action={action}&limit=200")).await;

    audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied" && e["details"]["reason"] == reason)
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_tripped_step_up_throttle_is_audited_once_for_the_person() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    enrol(&admin).await;
    let n = online_nodes(&h, &["db-1"]).await;
    let revoke = format!("/api/v1/servers/{}/revoke", n[0].id);
    let wrong = json!({"confirm_hostname": "db-1", "totp_code": "000000"});

    for _ in 0..10 {
        assert_eq!(admin.post(&revoke, wrong.clone()).await.0, StatusCode::FORBIDDEN);
    }

    // Throttled now, on revoke, remove and /auth/step-up alike...
    for _ in 0..3 {
        assert_eq!(admin.post(&revoke, wrong.clone()).await.0, StatusCode::TOO_MANY_REQUESTS);
    }

    let (s, _) = admin.call(Method::DELETE, &format!("/api/v1/servers/{}", n[0].id), Some(wrong.clone())).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    let (s, _) = admin.post("/api/v1/auth/step-up", json!({"code": "000000"})).await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);

    // ...and the first refusal alone is audited, with no code in it.
    let on_nodes = denials(&admin, "server.", "too many wrong codes").await;
    let on_step_up = denials(&admin, "auth.step_up", "too many wrong codes").await;
    assert_eq!((on_nodes.len(), on_step_up.len()), (1, 0), "{on_nodes:?} {on_step_up:?}");
    assert_eq!(on_nodes[0]["action"], "server.revoke");
    assert_eq!(on_nodes[0]["details"].as_object().unwrap().len(), 1, "only the reason: {}", on_nodes[0]);
}

#[tokio::test]
async fn a_tripped_step_up_is_audited_once() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    enrol(&admin).await;

    for _ in 0..10 {
        assert_eq!(admin.post("/api/v1/auth/step-up", json!({"code": "000000"})).await.0, StatusCode::UNAUTHORIZED);
    }

    for _ in 0..3 {
        assert_eq!(
            admin.post("/api/v1/auth/step-up", json!({"code": "000000"})).await.0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    let throttled = denials(&admin, "auth.step_up", "too many wrong codes").await;
    assert_eq!(throttled.len(), 1, "{throttled:?}");
    assert_eq!(throttled[0]["details"].as_object().unwrap().len(), 1, "only the reason: {}", throttled[0]);
}
