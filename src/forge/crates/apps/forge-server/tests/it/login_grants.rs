//! Login grants (D-333): which accounts a person may use on a node, checked
//! by the server when a terminal opens, for each command and for tunnels.

use forge_core::login_grants::{GrantMode, LoginUse};
use forge_core::model::{AgentStatus, NodeRole, SshEndpoint};
use forge_core::ports::{ServerRepository, SshEndpointRepository};
use forge_core::tags::FactsRepository;
use forge_core::{ServerId, Timestamp};
use futures::{SinkExt, StreamExt};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::api_authz::test_node;
use crate::common::*;

const GRANTS: &str = "/api/v1/remote-access/login-grants";
const POLICY: &str = "/api/v1/remote-access/login-policy";
const ACCESS: &str = "/api/v1/remote-access/access";

/// A node with the ordinary account `deploy` and the privileged `admin`.
pub(crate) async fn node(h: &Harness, name: &str) -> ServerId {
    let server = test_node(h, name, NodeRole::Worker, AgentStatus::Online);
    let store = &h.app.state.store;
    store.create_server(&server).await.unwrap();
    let facts = json!({
        "login_accounts": ["root", "admin", "deploy"],
        "privileged_accounts": [{ "name": "admin", "why": ["sudo"] }, { "name": "root", "why": ["uid 0"] }],
    });
    store.put_facts(server.id, &facts, Timestamp(1)).await.unwrap();
    let endpoint = SshEndpoint {
        server_id: server.id,
        host: "127.0.0.1".into(),
        // Nothing listens here: a command that is allowed ends in a failed connection.
        port: 9,
        host_key_fingerprint: "SHA256:x".into(),
        updated_at: Timestamp(1),
    };
    store.put_ssh_endpoint(&endpoint).await.unwrap();

    server.id
}

/// Without a required second factor, which these tests are not about.
pub(crate) async fn start() -> Harness {
    start_with(|c| c.security.require_mfa = false).await
}

pub(crate) async fn operator(h: &Harness, admin: &Client, email: &str) -> Client {
    user_with_role(h, admin, email, "operator", &format!("workspace:{}", h.default_org)).await
}

pub(crate) async fn admin(h: &Harness) -> Client {
    Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await
}

async fn check(c: &Client, node: ServerId, login: &str) -> (StatusCode, Value) {
    c.get(&format!("/api/v1/servers/{node}/terminal/check?login={login}")).await
}

async fn grant(c: &Client, body: Value) -> Value {
    let (s, v) = c.post(GRANTS, body).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");

    v
}

#[tokio::test]
async fn an_account_works_only_with_a_grant() {
    let h = start().await;
    let admin = admin(&h).await;
    let (web, db) = (node(&h, "web-1").await, node(&h, "db-1").await);
    let ops = operator(&h, &admin, "ops@example.com").await;

    let (s, e) = check(&ops, web, "deploy").await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("login_not_granted")), "{e}");
    let (_, log) = admin.get("/api/v1/audit?action=terminal.open").await;
    assert_eq!(log[0]["outcome"], "denied", "the refusal is audited: {log}");

    let g = grant(&admin, json!({ "user": "ops@example.com", "scope": format!("server:{web}"), "any_account": true }))
        .await;
    assert_eq!((g["grantee"]["name"].as_str(), g["scope"]["name"].as_str()), (Some("ops@example.com"), Some("web-1")));
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::OK);
    assert_eq!(check(&ops, db, "deploy").await.0, StatusCode::FORBIDDEN, "another node");

    for privileged in ["admin", "root", "ghost"] {
        let (s, e) = check(&ops, web, privileged).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "a wildcard does not cover `{privileged}`: {e}");
    }

    let (_, mine) = ops.get(&format!("{ACCESS}?server={web}")).await;
    assert_eq!(mine["enforced"], true, "{mine}");
    assert_eq!(mine["nodes"][0]["accounts"], json!(["deploy"]));
    assert_eq!(mine["nodes"][0]["default_account"], "deploy");
    let (s, _) = ops.get(&format!("{ACCESS}?user={ADMIN_EMAIL}")).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "somebody else's access needs user.manage");

    let id = g["id"].as_str().unwrap();
    assert_eq!(admin.call(Method::DELETE, &format!("{GRANTS}/{id}"), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::FORBIDDEN, "taken away again");
}

#[tokio::test]
async fn the_first_administrator_is_not_locked_out() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;

    // Root also needs a node with bound certificates, which comes later.
    let (_, e) = check(&admin, web, "root").await;
    assert_ne!(e["title"], "login_not_granted", "{e}");
    assert_eq!(check(&admin, web, "deploy").await.0, StatusCode::OK);
}

#[tokio::test]
async fn while_grants_only_report_everybody_connects_and_is_listed() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let ops = operator(&h, &admin, "ops@example.com").await;

    let (s, v) = admin.put(POLICY, json!({ "mode": "report" })).await;
    assert_eq!((s, v["mode"].as_str()), (StatusCode::OK, Some("report")), "{v}");
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::OK);
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::OK);

    let (_, v) = admin.get(POLICY).await;
    let f = &v["findings"][0];
    assert_eq!((f["user"]["name"].as_str(), f["node"]["name"].as_str()), (Some("ops@example.com"), Some("web-1")));
    assert_eq!((f["account"].as_str(), f["reason"].as_str()), (Some("deploy"), Some("account_not_granted")), "{f}");
    assert_eq!(f["count"], 2);

    let (s, _) = ops.put(POLICY, json!({ "mode": "report" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "an operator cannot change it");
    let (_, v) = admin.put(POLICY, json!({ "mode": "enforce" })).await;
    assert_eq!(v["findings"], json!([]), "old findings go");
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::FORBIDDEN);
    assert_eq!(h.app.state.remote.logins.mode().await.unwrap(), GrantMode::Enforce);
}

/// Runs one command and returns the frames the server answers with.
async fn exec(h: &Harness, c: &Client, node: ServerId, login: &str, command: &str) -> Vec<Value> {
    let token = super::container_shell::api_key(c).await;
    let url = format!("{}/api/v1/servers/{node}/exec?login={login}", h.base.replacen("http", "ws", 1));
    let mut req = url.into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    let mut ws = tokio_tungstenite::connect_async(req).await.unwrap().0;
    ws.send(Message::Text(json!({ "type": "exec", "command": command }).to_string().into())).await.unwrap();

    let mut frames = Vec::new();

    while let Some(Ok(m)) = ws.next().await {
        if let Message::Text(t) = m {
            frames.push(serde_json::from_str::<Value>(&t).unwrap());
        }
    }

    frames
}

#[tokio::test]
async fn a_grant_with_commands_allows_those_and_no_shell() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let ops = operator(&h, &admin, "ops@example.com").await;
    let body = json!({ "user": "ops@example.com", "scope": format!("server:{web}"), "accounts": ["deploy"],
                       "commands": ["uptime"] });
    grant(&admin, body).await;

    let (s, e) = check(&ops, web, "deploy").await;
    assert_eq!(s, StatusCode::FORBIDDEN, "no shell: {e}");
    let (s, e) = ops.get(&format!("/api/v1/servers/{web}/terminal/check?login=deploy&exec=true")).await;
    assert_eq!(s, StatusCode::OK, "commands are checked one by one: {e}");

    let refused = exec(&h, &ops, web, "deploy", "uptime; id").await;
    assert_eq!(refused.last().unwrap()["reason"], "login_not_granted", "{refused:?}");
    let allowed = exec(&h, &ops, web, "deploy", "uptime").await;
    assert_eq!(allowed.last().unwrap()["reason"], "connect_failed", "past the grant check: {allowed:?}");
}

#[tokio::test]
async fn joining_a_group_needs_the_right_to_hand_out_its_logins() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let ops = operator(&h, &admin, "ops@example.com").await;
    let (s, group) = admin.post("/api/v1/access/groups", json!({ "name": "web" })).await;
    assert!(s.is_success(), "{group}");
    grant(&admin, json!({ "group": "web", "scope": format!("server:{web}"), "accounts": ["deploy"] })).await;

    // Somebody who manages people but may not hand out logins.
    let ops_id = h.app.state.remote.directory.find_user("ops@example.com").await.unwrap();
    let (s, p) =
        admin.post("/api/v1/access/profiles", json!({ "name": "people", "actions": ["view", "user.manage"] })).await;
    assert!(s.is_success(), "{p}");
    let people =
        user_with_role(&h, &admin, "people@example.com", "customer", &format!("workspace:{}", h.default_org)).await;
    let body = json!({ "login": "people@example.com", "profile_id": p["id"], "scope": format!("workspace:{}", h.default_org) });
    let (s, v) = admin.post("/api/v1/access/assignments", body).await;
    assert!(s.is_success(), "{v}");

    let member = format!("/api/v1/access/groups/{}/members/{ops_id}", group["id"].as_str().unwrap());
    assert_eq!(people.put(&member, json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::FORBIDDEN);
    assert!(admin.put(&member, json!({})).await.0.is_success());
    assert_eq!(check(&ops, web, "deploy").await.0, StatusCode::OK, "through the group");
}

#[tokio::test]
async fn an_open_session_ends_when_its_grant_goes() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    operator(&h, &admin, "ops@example.com").await;
    let user = h.app.state.remote.directory.find_user("ops@example.com").await.unwrap();
    let body = json!({ "user": "ops@example.com", "scope": format!("server:{web}"), "accounts": ["deploy"] });
    let g = grant(&admin, body).await;
    let logins = &h.app.state.remote.logins;
    let login = forge_remote_policy::Login { user, server: web, account: "deploy", want: LoginUse::Shell };
    assert!(logins.still(&login).await);
    admin.call(Method::DELETE, &format!("{GRANTS}/{}", g["id"].as_str().unwrap()), None).await;
    assert!(!logins.still(&login).await);
}

#[tokio::test]
async fn a_tunnel_to_the_ssh_port_needs_its_own_grant() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let ops = operator(&h, &admin, "ops@example.com").await;
    let scope = format!("server:{web}");
    grant(&admin, json!({ "user": "ops@example.com", "scope": scope, "accounts": ["deploy"] })).await;
    let open = json!({ "target": { "kind": "ssh", "ref": web }, "bind": "127.0.0.1:2222" });

    let (s, e) = ops.post("/api/v1/tunnels", open.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("login_not_granted")), "{e}");
    grant(&admin, json!({ "user": "ops@example.com", "scope": scope, "ssh_tunnel": true })).await;
    let (s, e) = ops.post("/api/v1/tunnels", open).await;
    assert_eq!(s, StatusCode::CREATED, "{e}");
}
