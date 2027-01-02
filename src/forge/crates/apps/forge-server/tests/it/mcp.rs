//! MCP connectors end to end (GitHub issue #6): OAuth discovery, dynamic
//! client registration, consent in the console, audience-bound tokens,
//! `/mcp` tools that run the REST handlers, server-side modes, revocation.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use forge_server::App;
use forge_server::state::Services;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::common::*;

async fn start_mcp(max_mode: &str) -> Harness {
    start_mcp_pinned(max_mode, true).await
}

async fn start_mcp_pinned(max_mode: &str, pinned: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut config = test_config(dir.path());
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.public_url = pinned.then(|| format!("http://{}", api.local_addr().unwrap()));
    config.mcp.enabled = true;
    config.mcp.max_mode = forge_core::model::AgentMode::parse(max_mode).unwrap();

    // The development toggle must never give an agent MFA.
    config.dev_skip_mfa = false;
    let state = Services::build(config).await.unwrap();
    let init =
        forge_server::bootstrap::init_admin(&state, None, Some(ADMIN_EMAIL), "Admin", PASSWORD, false).await.unwrap();
    let app = App::start_with(state, api, agent).unwrap();

    Harness {
        base: format!("http://{}", app.api_addr),
        agent_url: format!("https://127.0.0.1:{}", app.agent_addr.port()),
        default_org: init.workspace_id.to_string(),
        app,
        dir,
    }
}

const REDIRECT: &str = "http://127.0.0.1:47123/callback";
const VERIFIER: &str = "an-agent-verifier-with-enough-entropy-0123456789";

fn challenge() -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, VERIFIER.as_bytes()).as_ref())
}

async fn register(h: &Harness, uris: Value) -> (StatusCode, Value) {
    Client::anonymous(&h.base)
        .post("/oauth/register", json!({ "client_name": "Test agent", "redirect_uris": uris }))
        .await
}

/// Runs authorize → consent → token for `client_id`; returns the token response.
async fn connect(h: &Harness, web: &Client, client_id: &str, mode: &str) -> (Value, String) {
    connect_with(h, web, client_id, json!({ "approve": true, "mode": mode })).await
}

/// [`connect`] with the consent page's whole answer (mode and scope).
async fn connect_with(h: &Harness, web: &Client, client_id: &str, answer: Value) -> (Value, String) {
    let res = format!("{}/mcp", h.base);
    let resp = web
        .http
        .get(format!("{}/oauth/authorize", h.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", REDIRECT),
            ("code_challenge", challenge().as_str()),
            ("code_challenge_method", "S256"),
            ("state", "st-1"),
            ("resource", res.as_str()),
        ])
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection(), "{}", resp.status());
    let loc = resp.headers()["location"].to_str().unwrap().to_owned();
    assert!(loc.starts_with("/connect?request="), "consent page, not a code: {loc}");
    let id = loc.trim_start_matches("/connect?request=").to_owned();

    let (s, page) = web.get(&format!("/api/v1/oauth/consent/{id}")).await;
    assert_eq!(s, StatusCode::OK, "{page}");
    assert_eq!(page["client"]["name"], "Test agent");
    assert_eq!(page["redirect_host"], "127.0.0.1:47123");
    assert_eq!(page["redirect_uri"], REDIRECT);

    let (s, d) = web.post(&format!("/api/v1/oauth/consent/{id}"), answer).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    let target = url::Url::parse(d["redirect"].as_str().unwrap()).unwrap();
    assert!(target.as_str().starts_with(REDIRECT));
    let get = |k: &str| target.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    assert_eq!(get("state").as_deref(), Some("st-1"));
    assert_eq!(get("iss").as_deref(), Some(h.base.as_str()));
    let code = get("code").unwrap();
    let tokens = token(
        h,
        &[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", VERIFIER),
            ("client_id", client_id),
            ("redirect_uri", REDIRECT),
            ("resource", res.as_str()),
        ],
    )
    .await;
    assert_eq!(tokens.0, StatusCode::OK, "{}", tokens.1);

    (tokens.1, id)
}

async fn token(h: &Harness, form: &[(&str, &str)]) -> (StatusCode, Value) {
    let r = reqwest::Client::new().post(format!("{}/oauth/token", h.base)).form(form).send().await.unwrap();
    let s = r.status();

    (s, r.json().await.unwrap_or(Value::Null))
}

async fn rpc(h: &Harness, bearer: Option<&str>, body: Value) -> reqwest::Response {
    let mut r = reqwest::Client::new().post(format!("{}/mcp", h.base)).json(&body);

    if let Some(b) = bearer {
        r = r.bearer_auth(b);
    }

    r.send().await.unwrap()
}

pub(crate) async fn rpc_ok(h: &Harness, bearer: &str, method: &str, params: Value) -> Value {
    let r = rpc(h, Some(bearer), json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).await;
    assert_eq!(r.status(), StatusCode::OK);

    r.json().await.unwrap()
}

#[tokio::test]
async fn discovery_registration_and_consent_bind_tokens_to_mcp() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let anon = Client::anonymous(&h.base);

    // Discovery (RFC 8414, RFC 9728) and the 401 that points to it.
    let (s, asm) = anon.get("/.well-known/oauth-authorization-server").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(asm["registration_endpoint"], format!("{}/oauth/register", h.base));
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));
    let (s, prm) = anon.get("/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(prm["resource"], format!("{}/mcp", h.base));
    let r = rpc(&h, None, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" })).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let wa = r.headers()["www-authenticate"].to_str().unwrap().to_owned();
    assert!(wa.contains("resource_metadata=") && wa.contains("/.well-known/oauth-protected-resource/mcp"), "{wa}");

    // Registration (RFC 7591): strict redirect URIs.
    for bad in [
        json!(["https://*.example.com/cb"]),
        json!(["https://example.com/cb#x"]),
        json!(["http://example.com/cb"]),
        json!([]),
    ] {
        let (s, e) = register(&h, bad.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
        assert!(e["error"] == "invalid_redirect_uri" || e["error"] == "invalid_client_metadata", "{e}");
    }

    let (s, reg) = register(&h, json!([REDIRECT])).await;
    assert_eq!(s, StatusCode::CREATED, "{reg}");
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    assert_eq!(reg["token_endpoint_auth_method"], "none");

    // A redirect URI that was not registered is refused, not followed. Only
    // the port of a loopback one is free (RFC 8252 section 7.3, D-363).
    for (redirect, status) in [
        ("http://127.0.0.1:47124/callback", StatusCode::SEE_OTHER),
        ("http://127.0.0.1:47124/other", StatusCode::BAD_REQUEST),
        ("http://192.0.2.1:47124/callback", StatusCode::BAD_REQUEST),
    ] {
        let r = web
            .http
            .get(format!("{}/oauth/authorize", h.base))
            .query(&[
                ("response_type", "code"),
                ("client_id", client_id.as_str()),
                ("redirect_uri", redirect),
                ("code_challenge", challenge().as_str()),
                ("code_challenge_method", "S256"),
            ])
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), status, "{redirect}");
    }

    // Consent: only the browser session (with CSRF) of the person who started it.
    let r = web
        .http
        .get(format!("{}/oauth/authorize", h.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", client_id.as_str()),
            ("redirect_uri", REDIRECT),
            ("code_challenge", challenge().as_str()),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .unwrap();
    let id = r.headers()["location"].to_str().unwrap().trim_start_matches("/connect?request=").to_owned();
    let mut no_csrf = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    no_csrf.csrf = None;
    let (s, _) = no_csrf.post(&format!("/api/v1/oauth/consent/{id}"), json!({ "approve": true })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "consent needs the CSRF token");
    let other = user_with_role(&h, &web, "dev@example.com", "developer", &format!("workspace:{}", h.default_org)).await;
    let (s, _) = other.get(&format!("/api/v1/oauth/consent/{id}")).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "another person cannot see or approve it");
    let (s, d) = web.post(&format!("/api/v1/oauth/consent/{id}"), json!({ "approve": false })).await;
    assert_eq!(s, StatusCode::OK);
    assert!(d["redirect"].as_str().unwrap().contains("error=access_denied"));
    let (s, _) = web.post(&format!("/api/v1/oauth/consent/{id}"), json!({ "approve": true })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "a request is decided once");

    // The full flow, read-only.
    let (tokens, _) = connect(&h, &web, &client_id, "read_only").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

    // The connector's token is refused on the REST API, even with a header
    // that looks like the in-process marker.
    let mut agent_rest = Client::anonymous(&h.base);
    agent_rest.bearer = Some(access.clone());
    let (s, e) = agent_rest.get("/api/v1/me").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{e}");
    let r = reqwest::Client::new()
        .get(format!("{}/api/v1/servers", h.base))
        .bearer_auth(&access)
        .header("mcp-dispatch", "1")
        .header("x-mcp-dispatch", "1")
        .header("x-forge-mcp-connection", "anything")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // Other tokens are refused at /mcp: an API key, the console session, a CLI token.
    let (s, key) = web.post("/api/v1/api-keys", json!({ "name": "k" })).await;
    assert!(s.is_success(), "{key}");
    let r =
        rpc(&h, Some(key["secret"].as_str().unwrap()), json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let r = web.http.post(format!("{}/mcp", h.base)).json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }));
    assert_eq!(r.send().await.unwrap().status(), StatusCode::UNAUTHORIZED);
    let cli_challenge = challenge();
    let r = web
        .http
        .get(format!("{}/oauth/authorize", h.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", "forge-app"),
            ("redirect_uri", "http://127.0.0.1:53682/callback"),
            ("code_challenge", cli_challenge.as_str()),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .unwrap();
    let url = url::Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    let code = url.query_pairs().find(|(k, _)| k == "code").unwrap().1.into_owned();
    let (_, cli) = token(
        &h,
        &[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", VERIFIER),
            ("client_id", "forge-app"),
            ("redirect_uri", "http://127.0.0.1:53682/callback"),
        ],
    )
    .await;
    let r = rpc(&h, cli["access_token"].as_str(), json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "a CLI token is not for /mcp");

    // MCP over Streamable HTTP.
    let init = rpc_ok(&h, &access, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {} })).await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let r = rpc(&h, Some(&access), json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await;
    assert_eq!(r.status(), StatusCode::ACCEPTED);
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "forge_list_nodes"));
    assert!(tools.iter().all(|t| t["annotations"]["readOnlyHint"] == true), "read-only lists only read tools");
    let nodes = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_nodes", "arguments": {} })).await;
    assert!(nodes["result"]["isError"].is_null(), "{nodes}");
    let refused =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_cancel_job", "arguments": { "job": "x" } })).await;
    assert_eq!(refused["result"]["isError"], true, "read-only cannot mutate: {refused}");
    let r = reqwest::Client::new().get(format!("{}/mcp", h.base)).bearer_auth(&access).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
    let r = reqwest::Client::new()
        .post(format!("{}/mcp", h.base))
        .bearer_auth(&access)
        .header("origin", "https://evil.example")
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN, "foreign Origin refused");

    // Refresh keeps the connection and its audience; a wrong resource is refused.
    let (s, _) = token(
        &h,
        &[("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("resource", "https://other/mcp")],
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, t2) = token(&h, &[("grant_type", "authorization_code"), ("code", "nope")]).await;
    assert!(t2.get("access_token").is_none());

    // Connected apps: listed, then revoked; the token stops at once.
    let (s, apps) = web.get("/api/v1/connected-apps").await;
    assert_eq!(s, StatusCode::OK);
    let conn = apps["connections"].as_array().unwrap().iter().find(|c| c["revoked_at"].is_null()).unwrap().clone();
    assert_eq!(conn["client_name"], "Test agent");
    assert_eq!(conn["mode"], "read_only");
    let (s, _) = web.post(&format!("/api/v1/connected-apps/{}/revoke", conn["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(s, StatusCode::OK);
    let r = rpc(&h, Some(&access), json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // Audit names the connector.
    let (_, log) = web.get("/api/v1/audit?limit=200").await;
    let items = log.as_array().cloned().or_else(|| log["items"].as_array().cloned()).unwrap_or_default();

    for a in ["oauth.client.register", "connector.approve", "connector.revoke"] {
        assert!(items.iter().any(|e| e["action"] == a), "missing audit {a}");
    }
}

#[tokio::test]
async fn auto_mode_runs_changes_through_the_rest_handlers_and_never_mfa() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "auto").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();

    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"forge_stack_service_action"), "{names:?}");
    assert!(names.contains(&"forge_deploy_stack"), "destructive tools are listed and wait for approval");

    // A stack Forge has no record of is not a known unprotected target, so
    // the change waits for a person instead of running (D-364).
    let r = rpc_ok(
        &h,
        &access,
        "tools/call",
        json!({
            "name": "forge_stack_service_action",
            "arguments": {
                "stack": "01a1d3c8-8cd8-7489-8be5-e69b2042ef24",
                "server_id": "01a1d3c4-8250-754a-988c-8474d92c6a86",
                "action": "restart",
            },
        }),
    )
    .await;
    assert!(r["result"]["structuredContent"]["approval_id"].is_string(), "{r}");

    // Arguments are validated before anything runs.
    let r =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_get_node", "arguments": { "node": "../me" } })).await;
    assert_eq!(r["result"]["isError"], true);
    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_deploy_stack", "arguments": {} })).await;
    assert_eq!(r["result"]["isError"], true, "arguments are checked before an approval is queued: {r}");

    // The mode cap: a Forge capped at read_only offers no Auto.
    let capped = start_mcp("read_only").await;
    let web2 = Client::login(&capped.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg2) = register(&capped, json!([REDIRECT])).await;
    let cid = reg2["client_id"].as_str().unwrap();
    let r = web2
        .http
        .get(format!("{}/oauth/authorize", capped.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", cid),
            ("redirect_uri", REDIRECT),
            ("code_challenge", challenge().as_str()),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .unwrap();
    let id = r.headers()["location"].to_str().unwrap().trim_start_matches("/connect?request=").to_owned();
    let (_, page) = web2.get(&format!("/api/v1/oauth/consent/{id}")).await;
    assert_eq!(page["modes"], json!(["read_only"]));
    let (s, _) = web2.post(&format!("/api/v1/oauth/consent/{id}"), json!({ "approve": true, "mode": "auto" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn ask_mode_waits_for_the_owner_who_runs_it_in_the_console() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "ask").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();

    // Changes are listed, marked as waiting for approval.
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let refresh = tools.iter().find(|t| t["name"] == "forge_refresh_stack").unwrap();
    assert!(refresh["description"].as_str().unwrap().contains("Waits for approval"), "{refresh}");
    assert!(tools.iter().any(|t| t["name"] == "forge_approval_status"));

    // A change becomes a pending approval instead of running.
    let stack = "01a1d3c8-8cd8-7489-8be5-e69b2042ef24";
    let r =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_refresh_stack", "arguments": { "stack": stack } }))
            .await;
    assert!(r["result"]["isError"].is_null(), "{r}");
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap().to_owned();
    assert_eq!(r["result"]["structuredContent"]["status"], "pending");
    let st =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_approval_status", "arguments": { "approval": id } }))
            .await;
    assert_eq!(st["result"]["structuredContent"]["status"], "pending", "{st}");

    // The agent cannot approve its own request.
    let r = reqwest::Client::new()
        .post(format!("{}/api/v1/approvals/{id}/approve", h.base))
        .bearer_auth(&access)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // Nor can another person.
    let other = user_with_role(&h, &web, "ops@example.com", "operator", &format!("workspace:{}", h.default_org)).await;
    let (s, _) = other.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN, "{s}");

    // The owner sees it and approves: it runs once, as them, through the REST handler.
    let (_, mine) = web.get("/api/v1/approvals?status=pending").await;
    let item = mine["approvals"].as_array().unwrap().iter().find(|a| a["id"] == id.as_str()).unwrap().clone();
    assert_eq!(item["action"], "forge_refresh_stack");
    assert_eq!(item["requester"], "Test agent");
    let (s, done) = web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "failed", "the stack does not exist: {done}");
    assert!(done["error"].as_str().unwrap().contains("not found"), "{done}");
    let (s, _) = web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "single use");
    let st =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_approval_status", "arguments": { "approval": id } }))
            .await;
    assert_eq!(st["result"]["structuredContent"]["status"], "failed", "{st}");

    // Denied.
    let r =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_refresh_stack", "arguments": { "stack": stack } }))
            .await;
    let id2 = r["result"]["structuredContent"]["approval_id"].as_str().unwrap().to_owned();
    let (s, d) = web.post(&format!("/api/v1/approvals/{id2}/deny"), json!({})).await;
    assert_eq!((s, d["status"].as_str()), (StatusCode::OK, Some("denied")));

    // Outside the console (the CLI, scripts) the owner may deny but never approve.
    let (_, key) = web.post("/api/v1/api-keys", json!({ "name": "cli" })).await;
    let key = key["secret"].as_str().unwrap().to_owned();
    let r =
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_refresh_stack", "arguments": { "stack": stack } }))
            .await;
    let id3 = r["result"]["structuredContent"]["approval_id"].as_str().unwrap().to_owned();
    let cli = reqwest::Client::new();
    let r = cli.post(format!("{}/api/v1/approvals/{id3}/approve", h.base)).bearer_auth(&key).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = cli.get(format!("{}/api/v1/approvals?status=pending", h.base)).bearer_auth(&key).send().await.unwrap();
    let listed: serde_json::Value = r.json().await.unwrap();
    assert!(listed["approvals"].as_array().unwrap().iter().any(|a| a["id"] == id3.as_str()), "{listed}");
    let r = cli.post(format!("{}/api/v1/approvals/{id3}/deny", h.base)).bearer_auth(&key).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let d: serde_json::Value = r.json().await.unwrap();
    assert_eq!(d["status"], "denied");

    // Auto mode: destructive tools wait for approval too.
    let (tokens, _) = connect(&h, &web, &client_id, "auto").await;
    let auto = tokens["access_token"].as_str().unwrap().to_owned();
    let r =
        rpc_ok(&h, &auto, "tools/call", json!({ "name": "forge_deploy_stack", "arguments": { "stack": stack } })).await;
    assert_eq!(r["result"]["structuredContent"]["status"], "pending", "{r}");

    let (_, log) = web.get("/api/v1/audit?action=mcp.approval").await;
    let acts: Vec<&str> = log.as_array().unwrap().iter().filter_map(|e| e["action"].as_str()).collect();
    assert!(acts.contains(&"mcp.approval.request") && acts.contains(&"mcp.approval.decide"), "{acts:?}");
}

const STACK: &str = "01a1d3c8-8cd8-7489-8be5-e69b2042ef24";

/// Queues `tool` on `stack` and returns the approval id.
async fn ask(h: &Harness, access: &str, tool: &str) -> String {
    let r = rpc_ok(h, access, "tools/call", json!({ "name": tool, "arguments": { "stack": STACK } })).await;
    r["result"]["structuredContent"]["approval_id"].as_str().unwrap_or_else(|| panic!("not queued: {r}")).to_owned()
}

pub(crate) async fn approval(web: &Client, id: &str) -> Value {
    let (s, a) = web.get(&format!("/api/v1/approvals/{id}")).await;
    assert_eq!(s, StatusCode::OK, "{a}");

    a
}

/// Denied `mcp.approval.decide` entries that name `id`.
async fn refusals(web: &Client, id: &str) -> Vec<String> {
    let (_, log) = web.get("/api/v1/audit?action=mcp.approval.decide&limit=200").await;
    log.as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied")
        .map(Value::to_string)
        .filter(|e| e.contains(id))
        .collect()
}

#[tokio::test]
async fn revoking_a_connection_or_client_cancels_its_approvals_and_refusals_are_audited() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "ask").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();

    // A destructive tool needs an MFA-verified session to approve, even when
    // its route alone is not under the MFA guardrail.
    let deploy = ask(&h, &access, "forge_deploy_stack").await;
    assert_eq!(approval(&web, &deploy).await["mfa_required"], true);
    let (s, e) = web.post(&format!("/api/v1/approvals/{deploy}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    assert!(e.to_string().contains("step_up_required"), "{e}");
    assert_eq!(refusals(&web, &deploy).await.len(), 1, "the step-up refusal is audited");

    // An API key cannot approve; that refusal is audited too.
    let refresh = ask(&h, &access, "forge_refresh_stack").await;
    let (_, key) = web.post("/api/v1/api-keys", json!({ "name": "cli" })).await;
    let r = reqwest::Client::new()
        .post(format!("{}/api/v1/approvals/{refresh}/approve", h.base))
        .bearer_auth(key["secret"].as_str().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert_eq!(refusals(&web, &refresh).await.len(), 1, "{:?}", refusals(&web, &refresh).await);

    // Revoking the connection cancels what it was waiting for.
    let (_, apps) = web.get("/api/v1/connected-apps").await;
    let conn = apps["connections"].as_array().unwrap().iter().find(|c| c["revoked_at"].is_null()).unwrap().clone();
    let (s, d) = web.post(&format!("/api/v1/connected-apps/{}/revoke", conn["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    assert_eq!(d["cancelled_approvals"], 2, "{d}");

    for id in [&deploy, &refresh] {
        assert_eq!(approval(&web, id).await["status"], "cancelled");
        let (s, _) = web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
        assert_eq!(s, StatusCode::CONFLICT, "a cancelled request never runs");
    }

    let (s, _) = web.post(&format!("/api/v1/approvals/{refresh}/deny"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(refusals(&web, &refresh).await.len(), 3, "both later refusals are audited");
    let (_, log) = web.get("/api/v1/audit?action=mcp.approval.cancel").await;
    assert_eq!(log.as_array().unwrap().len(), 2, "{log}");

    // Revoking the client cancels the requests of every connection made with it.
    let (tokens, _) = connect(&h, &web, &client_id, "ask").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let id = ask(&h, &access, "forge_refresh_stack").await;
    let (s, d) = web.post(&format!("/api/v1/oauth/clients/{client_id}/revoke"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    assert_eq!(d["cancelled_approvals"], 1, "{d}");
    assert_eq!(approval(&web, &id).await["status"], "cancelled");
}

/// Another control plane on the same database, with different `[mcp]`
/// settings, as after an operator changed the configuration and restarted.
async fn restart_with(h: &Harness, enabled: bool, max_mode: &str) -> (forge_server::App, String) {
    let mut config = test_config(h.dir.path());
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.public_url = Some(format!("http://{}", api.local_addr().unwrap()));
    config.mcp.enabled = enabled;
    config.mcp.max_mode = forge_core::model::AgentMode::parse(max_mode).unwrap();
    config.dev_skip_mfa = false;
    let state = Services::build(config).await.unwrap();
    let app = App::start_with(state, api, agent).unwrap();
    let base = format!("http://{}", app.api_addr);

    (app, base)
}

#[tokio::test]
async fn approving_rechecks_that_connectors_are_on_and_the_mode_still_allows_it() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "ask").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let id = ask(&h, &access, "forge_refresh_stack").await;

    // The server cap was lowered to read-only: the change can no longer run.
    let (_app, base) = restart_with(&h, true, "read_only").await;
    let capped = Client::login(&base, ADMIN_EMAIL, PASSWORD).await;
    let (s, e) = capped.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e.to_string().contains("mode"), "{e}");

    // Connectors were turned off.
    let (_app2, base2) = restart_with(&h, false, "auto").await;
    let off = Client::login(&base2, ADMIN_EMAIL, PASSWORD).await;
    let (s, e) = off.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(refusals(&web, &id).await.len(), 2, "each refusal is audited");

    // Nothing ran; with the original settings the owner can still decide it.
    assert_eq!(approval(&web, &id).await["status"], "pending");
    let (s, d) = web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, d["status"].as_str()), (StatusCode::OK, Some("failed")), "{d}");
}

#[tokio::test]
async fn expired_requests_do_not_block_new_ones() {
    use forge_core::ports::ApprovalRepository;
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "ask").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let first = ask(&h, &access, "forge_refresh_stack").await;

    // Ten requests that expired without a decision (the per-connection limit).
    let store = &h.app.state.store;
    let template = store.get_approval(&first).await.unwrap().unwrap();
    let now = i64::try_from(std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis()).unwrap();
    let mut old = Vec::new();

    for i in 0..10 {
        let mut a = template.clone();
        a.id = format!("ap_expired_{i}");
        a.created_at = forge_core::Timestamp(now - 20 * 60 * 1000);
        a.expires_at = forge_core::Timestamp(now - 5 * 60 * 1000);
        store.create_approval(&a).await.unwrap();
        old.push(a.id);
    }

    // A decided request from long ago, past retention.
    let mut stale = template.clone();
    stale.id = "ap_stale".into();
    stale.status = forge_core::model::ApprovalStatus::Denied;
    stale.created_at = forge_core::Timestamp(1_000);
    store.create_approval(&stale).await.unwrap();

    let next = ask(&h, &access, "forge_refresh_stack").await;
    assert_ne!(next, first);

    for id in &old {
        assert_eq!(store.get_approval(id).await.unwrap().unwrap().status.as_str(), "expired");
    }

    let (_, list) = web.get("/api/v1/approvals?status=expired").await;
    assert_eq!(list["approvals"].as_array().unwrap().len(), old.len(), "expired ones can be listed: {list}");
    assert!(store.get_approval("ap_stale").await.unwrap().is_none(), "old decided requests are dropped");
    assert_eq!(store.get_approval(&first).await.unwrap().unwrap().status.as_str(), "pending", "open requests stay");
}

#[tokio::test]
async fn connector_endpoints_need_a_pinned_address() {
    let h = start_mcp_pinned("auto", false).await;

    // An administrator signs in (records a last-admin address), which OAuth
    // must still not use.
    let _admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let anon = Client::anonymous(&h.base);

    for path in ["/.well-known/oauth-authorization-server", "/.well-known/oauth-protected-resource/mcp"] {
        let (s, v) = anon.get(path).await;
        assert_eq!(s, StatusCode::CONFLICT, "{path}: {v}");
        assert!(v.to_string().contains("no_public_address"), "{v}");
    }

    let (s, v) = register(&h, json!([REDIRECT])).await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    let r = rpc(&h, None, json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    h.app.stop().await;
}

// ------------------------------------------------------------ protocol eras (MCP-01)

const MODERN: &str = "2026-07-28";

fn modern_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { "name": "ForgeFixture", "version": "1.0" },
    })
}

/// Sends `body` with exactly these headers (and the bearer, if any).
async fn raw(h: &Harness, bearer: Option<&str>, headers: &[(&str, &str)], body: String) -> reqwest::Response {
    let mut r = reqwest::Client::new().post(format!("{}/mcp", h.base)).body(body);

    for (k, v) in headers {
        r = r.header(*k, *v);
    }

    if let Some(b) = bearer {
        r = r.bearer_auth(b);
    }

    r.send().await.unwrap()
}

/// Headers a conforming 2026-07-28 client sends for `method` (and `name`).
fn modern_headers<'a>(method: &'a str, name: Option<&'a str>) -> Vec<(&'a str, &'a str)> {
    let mut v = vec![
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
        ("mcp-protocol-version", MODERN),
        ("mcp-method", method),
    ];

    if let Some(n) = name {
        v.push(("mcp-name", n));
    }

    v
}

/// A conforming modern request; returns the status and body.
async fn modern(h: &Harness, bearer: &str, id: Value, method: &str, mut params: Value) -> (StatusCode, Value) {
    params["_meta"] = modern_meta();
    let name = params.get("name").and_then(Value::as_str).map(str::to_owned);
    let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
    let r = raw(h, Some(bearer), &modern_headers(method, name.as_deref()), body).await;
    assert_eq!(r.headers()["cache-control"], "no-store");
    let s = r.status();

    (s, r.json().await.unwrap_or(Value::Null))
}

pub(crate) async fn pending(web: &Client) -> usize {
    let (_, mine) = web.get("/api/v1/approvals?status=pending").await;

    mine["approvals"].as_array().map_or(0, Vec::len)
}

/// Connects a fresh client in `mode` and returns its access token.
pub(crate) async fn connected(h: &Harness, web: &Client, mode: &str) -> String {
    let (_, reg) = register(h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(h, web, &client_id, mode).await;

    tokens["access_token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn legacy_and_modern_clients_share_the_endpoint_and_the_tools() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;

    // Legacy handshake: every legacy revision is echoed; anything else,
    // 2026-07-28 included, falls back to the newest legacy one.
    for v in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"] {
        let r = rpc_ok(&h, &access, "initialize", json!({ "protocolVersion": v })).await;
        assert_eq!(r["result"]["protocolVersion"], v);
        assert!(r["result"].get("resultType").is_none(), "no modern fields for legacy clients: {r}");
    }

    for v in [MODERN, "1999-01-01", ""] {
        let r = rpc_ok(&h, &access, "initialize", json!({ "protocolVersion": v })).await;
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25", "{v}");
        assert_eq!(r["result"]["serverInfo"]["name"], "orbyn-forge");
    }

    // Modern: no handshake, discovery first.
    let (s, d) = modern(&h, &access, json!("d-1"), "server/discover", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    assert_eq!(d["id"], "d-1");
    let res = &d["result"];
    assert_eq!(res["resultType"], "complete");
    assert_eq!(res["supportedVersions"], json!([MODERN]));
    assert_eq!(res["capabilities"], json!({ "tools": { "listChanged": false } }));
    assert_eq!((res["ttlMs"].as_i64(), res["cacheScope"].as_str()), (Some(0), Some("private")));
    assert_eq!(res["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "orbyn-forge");
    assert!(res["instructions"].as_str().unwrap().contains("ask:"), "{res}");

    // The same tools, in the same order, in both eras.
    let legacy = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let (s, now) = modern(&h, &access, json!(2), "tools/list", json!({})).await;
    assert_eq!(s, StatusCode::OK);
    let names = |v: &Value| -> Vec<String> {
        v["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(names(&legacy), names(&now));
    assert_eq!(now["result"]["cacheScope"], "private");

    // A call: same handler, complete envelope, id kept with its type.
    let nodes = json!({ "name": "forge_list_nodes", "arguments": {} });
    let (s, r) = modern(&h, &access, json!(7), "tools/call", nodes).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["id"], 7);
    assert_eq!(r["result"]["resultType"], "complete");
    assert!(r["result"]["isError"].is_null(), "{r}");

    // Ask mode holds in the modern era: a change waits for the person.
    let change = json!({ "name": "forge_refresh_stack", "arguments": { "stack": STACK } });
    let (_, r) = modern(&h, &access, json!(8), "tools/call", change).await;
    assert_eq!(r["result"]["resultType"], "complete", "the RPC is complete, the change is not: {r}");
    assert_eq!(r["result"]["structuredContent"]["status"], "pending");
    assert_eq!(pending(&web).await, 1);

    let (s, r) = modern(&h, &access, json!(9), "ping", json!({})).await;
    assert_eq!((s, &r["result"]["resultType"]), (StatusCode::OK, &json!("complete")));

    // Era-specific method handling.
    let (s, r) = modern(&h, &access, json!(10), "initialize", json!({})).await;
    assert_eq!((s, r["error"]["code"].as_i64()), (StatusCode::BAD_REQUEST, Some(-32600)), "{r}");
    assert_eq!(r["error"]["data"]["supported"], json!([MODERN]));

    for m in ["resources/list", "prompts/list", "no/such"] {
        let (s, r) = modern(&h, &access, json!(11), m, json!({})).await;
        assert_eq!((s, r["error"]["code"].as_i64()), (StatusCode::NOT_FOUND, Some(-32601)), "{m}: {r}");
    }

    let r = rpc_ok(&h, &access, "no/such", json!({})).await;
    assert_eq!(r["error"]["code"], -32601, "legacy keeps 200 with an error");
    let r = rpc_ok(&h, &access, "resources/list", json!({})).await;
    assert_eq!(r["result"]["resources"], json!([]), "legacy probes still answer");

    let (s, r) = modern(&h, &access, json!(12), "tools/call", json!({ "name": "forge_nope", "arguments": {} })).await;
    assert_eq!((s, r["error"]["code"].as_i64()), (StatusCode::BAD_REQUEST, Some(-32602)));

    // Modern schemas mean what they say: null is not "left out".
    let (_, r) = modern(
        &h,
        &access,
        json!(13),
        "tools/call",
        json!({ "name": "forge_list_jobs", "arguments": { "status": null } }),
    )
    .await;
    assert_eq!(r["result"]["isError"], true, "{r}");

    // A modern token is the same token: it works for legacy requests too,
    // and no era state is kept between requests.
    let r = rpc_ok(&h, &access, "tools/list", json!({})).await;
    assert!(r["result"]["tools"].is_array());
}

/// One header-check case: name, headers, body, expected status and JSON-RPC code.
type HeaderCase = (&'static str, Vec<(&'static str, &'static str)>, String, StatusCode, Option<i64>);

#[tokio::test]
async fn malformed_or_mismatched_requests_never_dispatch() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;
    let refresh = json!({ "name": "forge_refresh_stack", "arguments": { "stack": STACK }, "_meta": modern_meta() });
    let body =
        |params: &Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }).to_string();
    let bare = json!({ "name": "forge_refresh_stack", "arguments": { "stack": STACK } });
    let no_version = vec![("mcp-method", "tools/call"), ("mcp-name", "forge_refresh_stack")];
    let code = |v: &Value| v["error"]["code"].as_i64();

    let cases: Vec<HeaderCase> = vec![
        (
            "no metadata",
            modern_headers("tools/call", Some("forge_refresh_stack")),
            body(&bare),
            StatusCode::BAD_REQUEST,
            Some(-32602),
        ),
        (
            "name header names another tool",
            modern_headers("tools/call", Some("forge_list_nodes")),
            body(&refresh),
            StatusCode::BAD_REQUEST,
            Some(-32020),
        ),
        ("no name header", modern_headers("tools/call", None), body(&refresh), StatusCode::BAD_REQUEST, Some(-32020)),
        (
            "method header differs",
            modern_headers("tools/list", Some("forge_refresh_stack")),
            body(&refresh),
            StatusCode::BAD_REQUEST,
            Some(-32020),
        ),
        ("no version header", no_version, body(&refresh), StatusCode::BAD_REQUEST, Some(-32020)),
        (
            "notification cannot run a tool",
            modern_headers("tools/call", Some("forge_refresh_stack")),
            json!({ "jsonrpc": "2.0", "method": "tools/call", "params": refresh.clone() }).to_string(),
            StatusCode::ACCEPTED,
            None,
        ),
        (
            "legacy notification cannot run a tool",
            vec![("content-type", "application/json")],
            json!({ "jsonrpc": "2.0", "method": "tools/call", "params": bare }).to_string(),
            StatusCode::ACCEPTED,
            None,
        ),
        ("batch", vec![], format!("[{}]", body(&refresh)), StatusCode::BAD_REQUEST, Some(-32600)),
        ("trailing data", vec![], format!("{} {{}}", body(&refresh)), StatusCode::BAD_REQUEST, Some(-32700)),
        ("not JSON", vec![], "{".into(), StatusCode::BAD_REQUEST, Some(-32700)),
        (
            "repeated key",
            vec![],
            r#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"tools/call"}"#.into(),
            StatusCode::BAD_REQUEST,
            Some(-32600),
        ),
        (
            "null id",
            vec![],
            r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#.into(),
            StatusCode::BAD_REQUEST,
            Some(-32600),
        ),
        ("no jsonrpc", vec![], r#"{"id":1,"method":"ping"}"#.into(), StatusCode::BAD_REQUEST, Some(-32600)),
        (
            "not JSON content",
            vec![("content-type", "text/plain")],
            body(&refresh),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Some(-32600),
        ),
        (
            "JSON refused",
            vec![("accept", "text/event-stream")],
            body(&refresh),
            StatusCode::NOT_ACCEPTABLE,
            Some(-32600),
        ),
        (
            "unknown legacy version header",
            vec![("mcp-protocol-version", "1999-01-01")],
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.into(),
            StatusCode::BAD_REQUEST,
            Some(-32600),
        ),
    ];

    for (what, headers, b, status, want) in cases {
        let r = raw(&h, Some(&access), &headers, b).await;
        assert_eq!(r.status(), status, "{what}");
        assert_eq!(r.headers()["cache-control"], "no-store", "{what}");
        let v: Value = r.json().await.unwrap_or(Value::Null);
        assert_eq!(code(&v), want, "{what}: {v}");
    }

    assert_eq!(pending(&web).await, 0, "nothing rejected was queued");

    // An unsupported modern version names what is supported, with the id.
    let mut future = refresh.clone();
    future["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2099-01-01");
    let mut headers = modern_headers("tools/call", Some("forge_refresh_stack"));
    headers[2] = ("mcp-protocol-version", "2099-01-01");
    let r = raw(&h, Some(&access), &headers, body(&future)).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    let v: Value = r.json().await.unwrap();
    assert_eq!(code(&v), Some(-32022), "{v}");
    assert_eq!(v["id"], 1);
    assert_eq!(v["error"]["data"], json!({ "supported": [MODERN], "requested": "2099-01-01" }));

    // An encoded name header is decoded before it is compared.
    let encoded = format!("=?base64?{}?=", base64::engine::general_purpose::STANDARD.encode("forge_refresh_stack"));
    let r = raw(&h, Some(&access), &modern_headers("tools/call", Some(encoded.as_str())), body(&refresh)).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(pending(&web).await, 1, "the valid request is the only one queued");

    // A client reply is accepted from legacy clients and refused from modern ones.
    let reply = r#"{"jsonrpc":"2.0","id":5,"result":{}}"#.to_owned();
    assert_eq!(raw(&h, Some(&access), &[], reply.clone()).await.status(), StatusCode::ACCEPTED);
    let r = raw(&h, Some(&access), &[("mcp-protocol-version", MODERN), ("mcp-method", "x")], reply).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);

    // Credentials are checked first, in both eras, and challenges are not cached.
    let r = raw(&h, None, &modern_headers("server/discover", None), body(&refresh)).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    assert!(r.headers().contains_key("www-authenticate"));
    assert_eq!(r.headers()["cache-control"], "no-store");
    let (_, key) = web.post("/api/v1/api-keys", json!({ "name": "not-a-connector" })).await;
    let key = key["secret"].as_str().unwrap();
    let discover =
        json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": modern_meta() } });
    let r = raw(&h, Some(key), &modern_headers("server/discover", None), discover.to_string()).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED, "API keys never reach /mcp");
}

#[tokio::test]
async fn whole_node_file_contents_never_reach_an_agent() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    for mode in ["read_only", "ask", "auto"] {
        let access = connected(&h, &web, mode).await;

        for root in ["node", " node "] {
            for (tool, args) in [
                ("forge_read_file", json!({ "node": "n1", "root": root, "path": "/etc/shadow" })),
                ("forge_search_files", json!({ "node": "n1", "root": root, "spec": { "content": "PRIVATE KEY" } })),
            ] {
                let r = rpc_ok(&h, &access, "tools/call", json!({ "name": tool, "arguments": args.clone() })).await;
                assert_eq!(r["result"]["isError"], true, "{mode} {tool}: {r}");
                assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("whole-node root"), "{r}");

                let call = json!({ "name": tool, "arguments": args });
                let (_, m) = modern(&h, &access, json!(1), "tools/call", call).await;
                assert_eq!(m["result"]["isError"], true, "{mode} {tool}: {m}");
            }
        }
    }

    assert_eq!(pending(&web).await, 0, "no approval was created that a person could run by mistake");
}

#[tokio::test]
async fn oversized_requests_are_refused_before_they_are_read() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;
    let pad = "x".repeat(1024 * 1024);
    let big = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping", "params": { "pad": pad } }).to_string();
    let r = raw(&h, Some(&access), &[("content-type", "application/json")], big).await;
    assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // GET and DELETE: no stream, no session.
    for m in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let r = reqwest::Client::new().request(m, format!("{}/mcp", h.base)).bearer_auth(&access).send().await.unwrap();
        assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(r.headers()["allow"], "POST");
    }
}

// ------------------------------------------------------------ OAuth interoperability (MCP-02)

/// A Forge that may read client metadata documents from loopback over
/// `http` (labs and tests only).
async fn start_mcp_local_metadata() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut config = test_config(dir.path());
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.public_url = Some(format!("http://{}", api.local_addr().unwrap()));
    config.mcp.enabled = true;
    config.mcp.metadata_allow_local = true;
    config.dev_skip_mfa = false;
    let state = Services::build(config).await.unwrap();
    let init =
        forge_server::bootstrap::init_admin(&state, None, Some(ADMIN_EMAIL), "Admin", PASSWORD, false).await.unwrap();
    let app = App::start_with(state, api, agent).unwrap();

    Harness {
        base: format!("http://{}", app.api_addr),
        agent_url: format!("https://127.0.0.1:{}", app.agent_addr.port()),
        default_org: init.workspace_id.to_string(),
        app,
        dir,
    }
}

/// Serves metadata documents on `listener`; returns how many were fetched.
fn serve_documents(
    listener: TcpListener,
    docs: Vec<(&'static str, Value)>,
) -> std::sync::Arc<std::sync::atomic::AtomicUsize> {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let mut router = axum::Router::new();

    for (path, doc) in docs {
        let hits = hits.clone();
        router = router.route(
            path,
            axum::routing::get(move || {
                hits.fetch_add(1, Ordering::SeqCst);
                let d = doc.clone();
                async move { axum::Json(d) }
            }),
        );
    }

    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    hits
}

/// `GET /oauth/authorize` for `client_id`, not following the redirect.
async fn authorize(
    http: &reqwest::Client,
    h: &Harness,
    client_id: &str,
    redirect: &str,
    resource: &str,
) -> reqwest::Response {
    http.get(format!("{}/oauth/authorize", h.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", redirect),
            ("code_challenge", challenge().as_str()),
            ("code_challenge_method", "S256"),
            ("state", "st-1"),
            ("resource", resource),
        ])
        .send()
        .await
        .unwrap()
}

fn location(r: &reqwest::Response) -> String {
    r.headers().get("location").map(|v| v.to_str().unwrap().to_owned()).unwrap_or_default()
}

#[tokio::test]
async fn connectors_named_by_a_metadata_document_sign_in_without_registering() {
    use std::sync::atomic::Ordering;

    let h = start_mcp_local_metadata().await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let anon = Client::anonymous(&h.base);
    let res = format!("{}/mcp", h.base);
    let docs = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", docs.local_addr().unwrap());
    let id = format!("{base}/client.json");
    let bad = format!("{base}/bad.json");
    let hits = serve_documents(
        docs,
        vec![
            (
                "/client.json",
                json!({
                    "client_id": id,
                    "client_name": "Test agent",
                    "redirect_uris": [REDIRECT],
                    "grant_types": ["authorization_code", "refresh_token"],
                    "response_types": ["code"],
                    "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
                    "token_endpoint_auth_method": "private_key_jwt",
                }),
            ),
            (
                "/bad.json",
                json!({
                    "client_id": "https://elsewhere.example/client.json",
                    "client_name": "X",
                    "redirect_uris": [REDIRECT],
                }),
            ),
        ],
    );

    let (_, asm) = anon.get("/.well-known/oauth-authorization-server").await;
    assert_eq!(asm["client_id_metadata_document_supported"], true);
    assert_eq!(asm["authorization_response_iss_parameter_supported"], true);
    assert!(asm["token_endpoint_auth_methods_supported"].as_array().unwrap().contains(&json!("none")));

    // Anonymous requests never make Forge fetch a URL.
    let r = authorize(&anon.http, &h, &id, REDIRECT, &res).await;
    assert!(r.status().is_redirection());
    assert!(location(&r).starts_with("/login"), "{}", location(&r));
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    // Signed in: the document is read and the publisher is shown.
    let r = authorize(&web.http, &h, &id, REDIRECT, &res).await;
    let loc = location(&r);
    assert!(loc.starts_with("/connect?request="), "{loc}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    let request = loc.trim_start_matches("/connect?request=");
    let (s, page) = web.get(&format!("/api/v1/oauth/consent/{request}")).await;
    assert_eq!(s, StatusCode::OK, "{page}");
    assert_eq!(page["client"]["client_id"], id.as_str());
    assert_eq!(page["client"]["metadata_host"], base.trim_start_matches("http://"));

    // Becoming known is on record, once, under the person who signed in.
    let (_, log) = web.get("/api/v1/audit?action=oauth.client.register&limit=50").await;
    let entries: Vec<&Value> = log.as_array().unwrap().iter().filter(|e| e["details"]["client_id"] == id).collect();
    assert_eq!(entries.len(), 1, "{log}");
    assert!(entries[0]["actor"].as_str().unwrap().starts_with("user:"), "{log}");

    // The full flow: consent, code, token, tools.
    let (tokens, _) = connect(&h, &web, &id, "read_only").await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    assert!(list["result"]["tools"].is_array(), "{list}");
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", id.as_str())];
    let (s, t) = token(&h, &form).await;
    assert_eq!(s, StatusCode::OK, "{t}");

    // Native clients pick a new loopback port each time (RFC 8252).
    let r = authorize(&web.http, &h, &id, "http://127.0.0.1:50999/callback", &res).await;
    assert!(location(&r).starts_with("/connect?request="), "any loopback port: {}", location(&r));

    // A request that cannot pass is refused before anything is fetched, and
    // reading the same document again records nothing new.
    let fetched = hits.load(Ordering::SeqCst);
    let query = [("response_type", "code"), ("client_id", id.as_str()), ("redirect_uri", REDIRECT)];
    let weak = [("code_challenge", "short"), ("code_challenge_method", "S256")];
    let r = web.http.get(format!("{}/oauth/authorize", h.base)).query(&query).query(&weak).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert_eq!(hits.load(Ordering::SeqCst), fetched);
    let (_, log) = web.get("/api/v1/audit?action=oauth.client.register&limit=50").await;
    assert_eq!(log.as_array().unwrap().iter().filter(|e| e["details"]["client_id"] == id).count(), 1, "{log}");

    // Scheme and host of the resource compare without case.
    let shouting = res.replacen("http://", "HTTP://", 1);
    let r = authorize(&web.http, &h, &id, REDIRECT, &shouting).await;
    assert!(location(&r).starts_with("/connect?request="), "{}", location(&r));

    // A document that does not name itself, or a redirect it does not list, is refused.
    assert_eq!(authorize(&web.http, &h, &bad, REDIRECT, &res).await.status(), StatusCode::BAD_REQUEST);
    let r = authorize(&web.http, &h, &id, "https://evil.example/callback", &res).await;
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);

    // A revoked client stays revoked: the document cannot bring it back.
    let encoded = url::form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>();
    let (s, d) = web.post(&format!("/api/v1/oauth/clients/{encoded}/revoke"), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{d}");
    assert_eq!(authorize(&web.http, &h, &id, REDIRECT, &res).await.status(), StatusCode::BAD_REQUEST);
    let next = t["refresh_token"].as_str().unwrap();
    let form = [("grant_type", "refresh_token"), ("refresh_token", next), ("client_id", id.as_str())];
    let (s, _) = token(&h, &form).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn metadata_documents_on_internal_addresses_are_never_fetched() {
    use std::sync::atomic::Ordering;

    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let res = format!("{}/mcp", h.base);
    let docs = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = docs.local_addr().unwrap().port();
    let hits = serve_documents(docs, vec![("/client.json", json!({}))]);

    for id in [
        format!("https://127.0.0.1:{port}/client.json"),
        format!("https://localhost:{port}/client.json"),
        format!("http://127.0.0.1:{port}/client.json"),
        "https://169.254.169.254/latest/meta-data".to_owned(),
        "https://[::ffff:127.0.0.1]/client.json".to_owned(),
    ] {
        let r = authorize(&web.http, &h, &id, REDIRECT, &res).await;
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{id}");
    }

    assert_eq!(hits.load(Ordering::SeqCst), 0, "no request reached the internal address");
}

#[tokio::test]
async fn a_refresh_token_is_spent_once_even_by_concurrent_requests() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(&h, &web, &client_id, "read_only").await;
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    let form =
        [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", client_id.as_str())];

    let (a, b) = tokio::join!(token(&h, &form), token(&h, &form));
    let ok = [a.0, b.0].iter().filter(|s| **s == StatusCode::OK).count();
    assert_eq!(ok, 1, "exactly one refresh wins: {a:?} {b:?}");

    // Replaying the spent token fails too.
    let (s, _) = token(&h, &form).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------- agent policy (D-364 to D-368)

/// A stack in a new environment, `protected` or not, on an enrolled (not
/// running) node: `(stack id, environment id, project id)`.
async fn seeded_stack(h: &Harness, admin: &Client, name: &str, protected: bool) -> (String, String, String) {
    use forge_core::ports::TenancyRepository as _;
    use forge_core::stacks::{Stack, StackKind, StackRepository as _, StackRevision};
    use forge_core::{Principal, Timestamp};

    let (_, token) = admin.post("/api/v1/enrollment-tokens", json!({ "ttl_minutes": 10 })).await;
    let dir = tempfile::tempdir().unwrap();
    let paths = forge_agent::StatePaths::new(dir.path());
    let config = forge_agent::AgentConfig::new(h.agent_url.clone());
    let facts =
        forge_agent::enroll::HostFacts { hostname: format!("lab-{name}"), os: "linux".into(), arch: "x86_64".into() };
    let node = forge_agent::enroll::enroll(&paths, config, token["token"].as_str().unwrap(), facts).await.unwrap();

    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": name })).await;
    let (_, project) = admin.post("/api/v1/projects", json!({ "name": name })).await;
    let (s, env) = admin
        .post(
            "/api/v1/environments",
            json!({ "name": name, "protected": protected, "cluster_id": cl["id"], "project_id": project["id"] }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{env}");

    let env_id: forge_core::EnvironmentId = env["id"].as_str().unwrap().parse().unwrap();
    let workspace = h.app.state.store.get_environment(env_id).await.unwrap().workspace_id;
    let id = forge_core::StackId::new();
    let now = Timestamp(0);
    let by = Principal::User(forge_core::UserId::new());
    let stack = Stack {
        id,
        workspace_id: workspace,
        environment_id: env_id,
        name: name.into(),
        kind: StackKind::Compose,
        default_server: node.server_id.to_string().parse().unwrap(),
        dir: None,
        revision: 1,
        deployed_revision: 0,
        env_sealed: None,
        env_keys: Vec::new(),
        created_by: by.clone(),
        created_at: now,
        updated_at: now,
    };
    let first = StackRevision {
        stack_id: id,
        revision: 1,
        content: "services: {}\n".into(),
        sha256: String::new(),
        note: None,
        author: by,
        created_at: now,
    };
    h.app.state.store.create_stack(&stack, &first).await.unwrap();

    (id.to_string(), env_id.to_string(), project["id"].as_str().unwrap().to_owned())
}

/// Connects `web`'s user with a fresh client in `mode`; returns the token.
async fn connected_as(h: &Harness, web: &Client, mode: &str) -> String {
    let (_, reg) = register(h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let (tokens, _) = connect(h, web, &client_id, mode).await;

    tokens["access_token"].as_str().unwrap().to_owned()
}

/// A connection limited to `scope`, through the consent page.
pub(crate) async fn scoped(h: &Harness, web: &Client, scope: Value) -> String {
    let (_, reg) = register(h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let answer = json!({ "approve": true, "mode": "auto", "scope": scope });
    let (tokens, _) = connect_with(h, web, &client_id, answer).await;

    tokens["access_token"].as_str().unwrap().to_owned()
}

/// A pinned, MCP-enabled Forge with `tweak` applied to its configuration.
pub(crate) async fn start_mcp_with(tweak: impl FnOnce(&mut forge_server::config::ServerConfig)) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut config = test_config(dir.path());
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent = TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.public_url = Some(format!("http://{}", api.local_addr().unwrap()));
    config.mcp.enabled = true;
    config.dev_skip_mfa = false;
    tweak(&mut config);
    let state = Services::build(config).await.unwrap();
    let init =
        forge_server::bootstrap::init_admin(&state, None, Some(ADMIN_EMAIL), "Admin", PASSWORD, false).await.unwrap();
    let app = App::start_with(state, api, agent).unwrap();

    Harness {
        base: format!("http://{}", app.api_addr),
        agent_url: format!("https://127.0.0.1:{}", app.agent_addr.port()),
        default_org: init.workspace_id.to_string(),
        app,
        dir,
    }
}

/// `mcp.tool.read` entries in the audit log.
async fn read_entries(web: &Client) -> Vec<Value> {
    let (_, log) = web.get("/api/v1/audit?action=mcp.tool.read&limit=200").await;

    log.as_array().unwrap().clone()
}

fn outside(r: &Value) -> bool {
    r["result"]["isError"] == true
        && r["result"]["content"][0]["text"].as_str().is_some_and(|t| t.contains("outside this connection's scope"))
}

#[tokio::test]
async fn auto_mode_runs_changes_directly_only_outside_protected_environments() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "auto").await;
    let (staging, ..) = seeded_stack(&h, &web, "staging", false).await;
    let (prod, ..) = seeded_stack(&h, &web, "prod", true).await;
    let refresh = |stack: &str| json!({ "name": "forge_refresh_stack", "arguments": { "stack": stack } });

    // Unprotected: runs through the handler, nothing queued.
    let r = rpc_ok(&h, &access, "tools/call", refresh(&staging)).await;
    assert!(r["result"]["structuredContent"]["approval_id"].is_null(), "ran directly: {r}");
    assert_eq!(pending(&web).await, 0);

    // Protected: waits for the person, and the console says why.
    let r = rpc_ok(&h, &access, "tools/call", refresh(&prod)).await;
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap_or_else(|| panic!("queued: {r}"));
    let a = approval(&web, id).await;
    assert!(a["summary"].as_str().unwrap().contains("protected environment"), "{a}");

    // Unknown: a stack Forge has no record of, or a job, never runs directly.
    for call in [
        refresh(STACK),
        json!({ "name": "forge_cancel_job", "arguments": { "job": "01a1d3c8-8cd8-7489-8be5-e69b2042ef24" } }),
    ] {
        let r = rpc_ok(&h, &access, "tools/call", call.clone()).await;
        let id = r["result"]["structuredContent"]["approval_id"].as_str();
        assert!(id.is_some(), "{call} must wait: {r}");
        let a = approval(&web, id.unwrap()).await;
        assert!(a["summary"].as_str().unwrap().contains("environment not known"), "{a}");
    }

    // An id Forge could never have given out is refused: nobody is asked.
    let r = rpc_ok(&h, &access, "tools/call", refresh("not-a-uuid")).await;
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("malformed"), "{r}");

    assert_eq!(pending(&web).await, 3);
}

#[tokio::test]
async fn concurrent_requests_never_pass_the_pending_approval_cap() {
    let h = start_mcp("ask").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;

    for _ in 0..7 {
        ask(&h, &access, "forge_refresh_stack").await;
    }

    // Four at once (the per-connection in-flight limit) race for three places.
    let calls = (0..4).map(|_| {
        rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_refresh_stack", "arguments": { "stack": STACK } }))
    });
    let results = futures::future::join_all(calls).await;
    let queued = results.iter().filter(|r| r["result"]["structuredContent"]["approval_id"].is_string()).count();

    assert_eq!(queued, 3, "{results:?}");
    assert_eq!(pending(&web).await, 10);
}

#[tokio::test]
async fn scoped_connections_reach_only_their_projects_and_environments() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (a, env_a, _) = seeded_stack(&h, &web, "alpha", false).await;
    let (b, _, project_b) = seeded_stack(&h, &web, "beta", false).await;
    let call = |tool: &str, stack: &str| json!({ "name": tool, "arguments": { "stack": stack } });

    // A scope must name something real; a refused answer leaves the request open.
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap();
    let r = web
        .http
        .get(format!("{}/oauth/authorize", h.base))
        .query(&[
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", REDIRECT),
            ("code_challenge", challenge().as_str()),
            ("code_challenge_method", "S256"),
        ])
        .send()
        .await
        .unwrap();
    let id = r.headers()["location"].to_str().unwrap().trim_start_matches("/connect?request=").to_owned();

    for bad in [
        json!({ "projects": [], "environments": [] }),
        json!({ "environments": ["01a1d3c8-8cd8-7489-8be5-e69b2042ef24"] }),
    ] {
        let (s, e) = web
            .post(&format!("/api/v1/oauth/consent/{id}"), json!({ "approve": true, "mode": "auto", "scope": bad }))
            .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    }

    let (s, _) = web.get(&format!("/api/v1/oauth/consent/{id}")).await;
    assert_eq!(s, StatusCode::OK, "still open");

    // Limited to environment A: only stack tools and its own approvals.
    let access = scoped(&h, &web, json!({ "environments": [env_a] })).await;
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"forge_refresh_stack") && names.contains(&"forge_approval_status"), "{names:?}");
    assert!(!names.contains(&"forge_list_nodes") && !names.contains(&"forge_read_file"), "{names:?}");
    assert!(names.contains(&"forge_list_stacks") && names.contains(&"forge_list_environments"), "{names:?}");

    // Lists are cut to the scope: stack A and environment A only.
    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_stacks", "arguments": {} })).await;
    let text = r["result"]["content"][0]["text"].as_str().unwrap().to_owned();
    assert!(text.contains(&a) && !text.contains(&b), "{r}");
    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_environments", "arguments": {} })).await;
    let envs: Value = serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let ids: Vec<&str> = envs.as_array().unwrap().iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(ids, vec![env_a.as_str()], "{r}");

    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_nodes", "arguments": {} })).await;
    assert!(outside(&r), "{r}");
    let r = rpc_ok(&h, &access, "tools/call", call("forge_get_stack", &b)).await;
    assert!(outside(&r), "another environment's stack: {r}");
    let r = rpc_ok(&h, &access, "tools/call", call("forge_refresh_stack", &b)).await;
    assert!(outside(&r), "{r}");

    let r = rpc_ok(&h, &access, "tools/call", call("forge_refresh_stack", STACK)).await;
    assert!(outside(&r), "a stack Forge does not know is in no scope: {r}");
    let r = rpc_ok(&h, &access, "tools/call", call("forge_get_stack", &a)).await;
    assert!(!outside(&r), "{r}");
    let r = rpc_ok(&h, &access, "tools/call", call("forge_refresh_stack", &a)).await;
    assert!(!outside(&r) && r["result"]["structuredContent"]["approval_id"].is_null(), "{r}");
    assert_eq!(pending(&web).await, 0, "nothing outside the scope was queued");

    // A project covers its environments.
    let access = scoped(&h, &web, json!({ "projects": [project_b] })).await;
    let r = rpc_ok(&h, &access, "tools/call", call("forge_get_stack", &b)).await;
    assert!(!outside(&r), "{r}");
    let r = rpc_ok(&h, &access, "tools/call", call("forge_get_stack", &a)).await;
    assert!(outside(&r), "{r}");

    // The console shows each connection's scope; older ones have none.
    let (_, apps) = web.get("/api/v1/connected-apps").await;
    let scopes: Vec<&Value> = apps["connections"].as_array().unwrap().iter().map(|c| &c["scope"]).collect();
    assert!(scopes.iter().any(|s| s["projects"] == json!([project_b])), "{apps}");
}

#[tokio::test]
async fn an_operation_key_names_one_change_however_often_it_is_asked() {
    let h = start_mcp("ask").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;
    let refresh = |stack: &str, key: &str| json!({ "name": "forge_refresh_stack", "arguments": { "stack": stack, "operation_key": key } });

    // Change tools take a key; reads do not.
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let schema = |n: &str| tools.iter().find(|t| t["name"] == n).unwrap()["inputSchema"].clone();
    assert!(schema("forge_refresh_stack")["properties"]["operation_key"].is_object());
    assert!(schema("forge_list_nodes")["properties"]["operation_key"].is_null());

    // A retry returns the first request; nothing new is queued.
    let first = rpc_ok(&h, &access, "tools/call", refresh(STACK, "retry-1")).await;
    let again = rpc_ok(&h, &access, "tools/call", refresh(STACK, "retry-1")).await;
    let id = first["result"]["structuredContent"]["approval_id"].as_str().unwrap();
    assert_eq!(again["result"]["structuredContent"]["approval_id"], id, "{again}");
    assert_eq!(pending(&web).await, 1);
    assert_eq!(approval(&web, id).await["operation_key"], "retry-1");

    // The key outlives the decision: a denied change stays denied.
    let (s, _) = web.post(&format!("/api/v1/approvals/{id}/deny"), json!({})).await;
    assert_eq!(s, StatusCode::OK);
    let after = rpc_ok(&h, &access, "tools/call", refresh(STACK, "retry-1")).await;
    assert_eq!(after["result"]["structuredContent"]["status"], "denied", "{after}");
    assert_eq!(pending(&web).await, 0);

    // One key, one change: other arguments are refused.
    let other = rpc_ok(&h, &access, "tools/call", refresh("01a1d3c4-8250-754a-988c-8474d92c6a86", "retry-1")).await;
    assert_eq!(other["result"]["isError"], true);
    assert!(other["result"]["content"][0]["text"].as_str().unwrap().contains("different change"), "{other}");

    // Keys are short plain strings, and only for changes.
    let r = rpc_ok(&h, &access, "tools/call", refresh(STACK, "no spaces")).await;
    assert_eq!(r["result"]["isError"], true, "{r}");
    let read = json!({ "name": "forge_list_nodes", "arguments": { "operation_key": "k" } });
    let r = rpc_ok(&h, &access, "tools/call", read).await;
    assert_eq!(r["result"]["isError"], true, "{r}");

    // Another connection's keys are its own.
    let other_access = connected(&h, &web, "ask").await;
    let r = rpc_ok(&h, &other_access, "tools/call", refresh(STACK, "retry-1")).await;
    assert_ne!(r["result"]["structuredContent"]["approval_id"], id, "{r}");
}

#[tokio::test]
async fn a_run_forge_never_finished_is_unknown_and_never_runs_again() {
    use forge_core::model::ApprovalStatus;
    use forge_core::ports::ApprovalRepository as _;

    let h = start_mcp("ask").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;
    let id = ask(&h, &access, "forge_refresh_stack").await;

    // Forge stopped after claiming the approval and before recording the
    // outcome: approved long ago, nothing finished.
    let a = h.app.state.store.get_approval(&id).await.unwrap().unwrap();
    let long_ago = forge_core::Timestamp(h.app.state.clock.now().0 - 11 * 60 * 1000);
    assert!(h.app.state.store.decide_approval(&id, ApprovalStatus::Approved, a.user_id, long_ago).await.unwrap());
    let claimed = h.app.state.store.get_approval(&id).await.unwrap().unwrap();
    assert_eq!(claimed.status, ApprovalStatus::Approved, "{claimed:?}");

    let seen = approval(&web, &id).await;
    assert_eq!(seen["status"], "unknown", "{seen}");
    assert!(seen["error"].as_str().unwrap().contains("check the target"), "{seen}");

    let (s, _) = web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "an unknown run is never approved again");
    let status = json!({ "name": "forge_approval_status", "arguments": { "approval": id } });
    let st = rpc_ok(&h, &access, "tools/call", status).await;
    assert_eq!(st["result"]["structuredContent"]["status"], "unknown", "{st}");

    // A run that was only slow still records what happened.
    let done = json!({ "ok": true });
    h.app.state.store.finish_approval(&id, ApprovalStatus::Executed, Some(&done), None).await.unwrap();
    assert_eq!(approval(&web, &id).await["status"], "executed");
}

#[tokio::test]
async fn sensitive_reads_are_audited_without_their_contents() {
    let h = start_mcp_with(|_| {}).await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "read_only").await;

    // An ordinary read leaves no read entry; the audit log is a sensitive one.
    rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_nodes", "arguments": {} })).await;
    assert!(read_entries(&web).await.is_empty());

    let audit = json!({ "name": "forge_audit_log", "arguments": { "limit": 5 } });
    let r = rpc_ok(&h, &access, "tools/call", audit).await;
    assert!(r["result"]["isError"].is_null(), "{r}");

    let entries = read_entries(&web).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    let e = entries[0].to_string();
    assert!(e.contains("forge_audit_log") && e.contains("\"bytes\"") && e.contains("\"http_status\":200"), "{e}");
    assert!(!e.contains("connector.approve"), "the contents stay out: {e}");

    // Off: nothing is recorded.
    let quiet = start_mcp_with(|c| c.mcp.audit_reads = false).await;
    let web = Client::login(&quiet.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&quiet, &web, "read_only").await;
    rpc_ok(&quiet, &access, "tools/call", json!({ "name": "forge_audit_log", "arguments": {} })).await;
    assert!(read_entries(&web).await.is_empty());
}

#[tokio::test]
async fn a_direct_auto_change_is_recorded_and_its_key_never_runs_it_twice() {
    use forge_core::model::ApprovalStatus;
    use forge_core::ports::ApprovalRepository as _;

    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "auto").await;
    let (staging, ..) = seeded_stack(&h, &web, "staging", false).await;
    let call = json!({ "name": "forge_refresh_stack", "arguments": { "stack": staging, "operation_key": "auto-1" } });
    let direct = || async {
        let all = h.app.state.store.list_approvals(None, None, 200).await.unwrap();
        all.into_iter().filter(|a| a.kind == "mcp.auto").collect::<Vec<_>>()
    };

    // The first call runs and leaves one finished record with the key.
    let first = rpc_ok(&h, &access, "tools/call", call.clone()).await;
    assert!(first["result"]["structuredContent"]["approval_id"].is_null(), "ran directly: {first}");
    let records = direct().await;
    assert_eq!(records.len(), 1, "{records:?}");
    let rec = &records[0];
    assert!(matches!(rec.status, ApprovalStatus::Executed | ApprovalStatus::Failed), "{rec:?}");
    assert_eq!(rec.operation_key.as_deref(), Some("auto-1"));
    assert!(rec.decided_by.is_none(), "nobody approved it");
    assert_eq!(pending(&web).await, 0);

    // A retry answers from the record and runs nothing again.
    let again = rpc_ok(&h, &access, "tools/call", call).await;
    assert_eq!(again["result"]["isError"], first["result"]["isError"], "{first} / {again}");
    assert_eq!(direct().await.len(), 1);

    // The console reads it like any approval, and nobody can approve it.
    let seen = approval(&web, &rec.id).await;
    assert_eq!(seen["kind"], "mcp.auto", "{seen}");
    let (s, _) = web.post(&format!("/api/v1/approvals/{}/approve", rec.id), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT);

    // A record Forge never finished is settled as unknown, and its key
    // never runs the change again.
    let stale = forge_core::model::Approval {
        id: "ap_stale_direct".into(),
        operation_key: Some("auto-2".into()),
        status: ApprovalStatus::Approved,
        result: None,
        error: None,
        decided_at: Some(forge_core::Timestamp(h.app.state.clock.now().0 - 11 * 60 * 1000)),
        ..rec.clone()
    };
    h.app.state.store.create_approval(&stale).await.unwrap();
    assert_eq!(approval(&web, "ap_stale_direct").await["status"], "unknown");
    let call = json!({ "name": "forge_refresh_stack", "arguments": { "stack": staging, "operation_key": "auto-2" } });
    let r = rpc_ok(&h, &access, "tools/call", call).await;
    assert_eq!(r["result"]["structuredContent"]["status"], "unknown", "{r}");
    assert_eq!(direct().await.len(), 2);
}

/// Approving re-reads where the target lives. A stack moved out of the
/// connection's scope, or an environment that became protected after the
/// request was queued, is refused with `409` and nothing runs. No API moves
/// a stack, so the test changes the records directly.
#[tokio::test]
async fn approving_refuses_a_target_that_left_the_scope_or_became_protected() {
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (a, env_a, _) = seeded_stack(&h, &web, "gamma", false).await;
    let (_, env_b, _) = seeded_stack(&h, &web, "delta", false).await;
    let (_, reg) = register(&h, json!([REDIRECT])).await;
    let client_id = reg["client_id"].as_str().unwrap().to_owned();
    let answer = json!({ "approve": true, "mode": "ask", "scope": { "environments": [env_a] } });
    let (tokens, _) = connect_with(&h, &web, &client_id, answer).await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let pool = h.app.state.store.pool();
    let refresh =
        |key: &str| json!({ "name": "forge_refresh_stack", "arguments": { "stack": a, "operation_key": key } });
    let queue = |r: Value| r["result"]["structuredContent"]["approval_id"].as_str().unwrap().to_owned();

    // The stack moves to an environment outside the scope.
    let first = queue(rpc_ok(&h, &access, "tools/call", refresh("move-1")).await);
    sqlx::query("UPDATE stacks SET environment_id = $1 WHERE id = $2")
        .bind(&env_b)
        .bind(&a)
        .execute(pool)
        .await
        .unwrap();
    let (s, e) = web.post(&format!("/api/v1/approvals/{first}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e.to_string().contains("scope"), "{e}");
    assert_eq!(approval(&web, &first).await["status"], "pending", "nothing ran");

    // Back in scope, but its environment became protected since the request.
    sqlx::query("UPDATE stacks SET environment_id = $1 WHERE id = $2")
        .bind(&env_a)
        .bind(&a)
        .execute(pool)
        .await
        .unwrap();
    let second = queue(rpc_ok(&h, &access, "tools/call", refresh("protect-1")).await);
    sqlx::query("UPDATE environments SET protected = 1 WHERE id = $1").bind(&env_a).execute(pool).await.unwrap();
    let (s, e) = web.post(&format!("/api/v1/approvals/{second}/approve"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e.to_string().contains("target changed"), "{e}");
    assert_eq!(approval(&web, &second).await["status"], "pending", "nothing ran");
    assert_eq!(refusals(&web, &first).await.len() + refusals(&web, &second).await.len(), 2, "each refusal is audited");
}

/// Two people with access to different environments each connect an agent
/// with no connection scope: each agent reaches only its person's stacks,
/// because Cedar runs in the handler as that person.
#[tokio::test]
async fn agents_of_people_with_disjoint_access_reach_only_their_own() {
    let h = start_mcp("auto").await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (a, env_a, _) = seeded_stack(&h, &admin, "east", false).await;
    let (b, env_b, _) = seeded_stack(&h, &admin, "west", false).await;
    let dev_a = user_with_role(&h, &admin, "dev-a@example.com", "developer", &format!("environment:{env_a}")).await;
    let dev_b = user_with_role(&h, &admin, "dev-b@example.com", "developer", &format!("environment:{env_b}")).await;
    let agent_a = connected_as(&h, &dev_a, "auto").await;
    let agent_b = connected_as(&h, &dev_b, "auto").await;
    let call = |tool: &str, stack: &str| json!({ "name": tool, "arguments": { "stack": stack } });

    for (agent, own, other) in [(&agent_a, &a, &b), (&agent_b, &b, &a)] {
        let r = rpc_ok(&h, agent, "tools/call", call("forge_get_stack", own)).await;
        assert_ne!(r["result"]["isError"], true, "own stack: {r}");
        let r = rpc_ok(&h, agent, "tools/call", call("forge_get_stack", other)).await;
        assert_eq!(r["result"]["isError"], true, "the other person's stack: {r}");
        let r = rpc_ok(&h, agent, "tools/call", call("forge_refresh_stack", other)).await;
        assert_eq!(r["result"]["isError"], true, "no change to the other person's stack: {r}");

        // Listing shows only what the person may see.
        let list = rpc_ok(&h, agent, "tools/call", json!({ "name": "forge_list_stacks", "arguments": {} })).await;
        let text = list["result"].to_string();
        assert!(text.contains(own.as_str()) && !text.contains(other.as_str()), "{list}");
    }

    assert_eq!(pending(&dev_a).await + pending(&dev_b).await, 0, "nothing was queued");
}

/// A person who loses access after their agent asked cannot run the change
/// by approving it: the handler authorizes the person at approve time.
#[tokio::test]
async fn approving_after_the_owner_lost_access_runs_nothing() {
    let h = start_mcp("auto").await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (a, env_a, _) = seeded_stack(&h, &admin, "north", false).await;
    let dev = user_with_role(&h, &admin, "dev-n@example.com", "developer", &format!("environment:{env_a}")).await;
    let agent = connected_as(&h, &dev, "ask").await;
    let refresh = json!({ "name": "forge_refresh_stack", "arguments": { "stack": a } });
    let r = rpc_ok(&h, &agent, "tools/call", refresh).await;
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap().to_owned();

    // The admin removes the person's only role.
    let (_, bindings) = admin.get("/api/v1/role-bindings").await;
    let me = dev.get("/api/v1/me").await.1;
    let binding = bindings.as_array().unwrap().iter().find(|b| b["user_id"] == me["user"]["id"]).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, _) = admin.call(reqwest::Method::DELETE, &format!("/api/v1/role-bindings/{binding}"), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    // Approving runs the request as the person, and the handler refuses it.
    let (s, d) = dev.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, d["status"].as_str()), (StatusCode::OK, Some("failed")), "{d}");
    assert!(d["error"].is_string(), "{d}");

    // The agent's own reads are refused too.
    let get = json!({ "name": "forge_get_stack", "arguments": { "stack": a } });
    let r = rpc_ok(&h, &agent, "tools/call", get).await;
    assert_eq!(r["result"]["isError"], true, "{r}");
}

// ---------------------------------------------------- optional tool sets (D-369, D-370)

#[tokio::test]
async fn preview_read_tools_are_hidden_until_enabled_and_return_allowed_fields() {
    let off = start_mcp("auto").await;
    let web = Client::login(&off.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&off, &web, "read_only").await;
    let list = rpc_ok(&off, &access, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(!names.contains(&"forge_list_projects"), "{names:?}");
    let r = rpc_ok(&off, &access, "tools/call", json!({ "name": "forge_list_projects", "arguments": {} })).await;
    assert_eq!(r["error"]["code"], -32602, "unknown while off: {r}");

    let h = start_mcp_with(|c| c.mcp.preview_tools = true).await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (s, p) = web.post("/api/v1/projects", json!({ "name": "payments" })).await;
    assert!(s.is_success(), "{p}");
    let access = connected(&h, &web, "read_only").await;

    // Listed in read-only mode, as reads.
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();

    for name in ["forge_list_projects", "forge_list_alarms", "forge_search_logs", "forge_list_sites"] {
        let t = tools.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name} not listed"));
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
    }

    // They run the REST handlers with the person's permissions.
    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_projects", "arguments": {} })).await;
    assert!(r["result"]["isError"].is_null(), "{r}");
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("payments"), "{r}");
    let firing = json!({ "name": "forge_list_alarms", "arguments": { "active": true } });
    let r = rpc_ok(&h, &access, "tools/call", firing).await;
    assert!(r["result"]["isError"].is_null(), "{r}");
    let r = rpc_ok(&h, &access, "tools/call", json!({ "name": "forge_list_sites", "arguments": {} })).await;
    assert!(r["result"]["isError"].is_null(), "{r}");

    // Arguments are checked before any handler runs.
    let bad = json!({ "name": "forge_get_release", "arguments": { "service": "../x", "number": "1" } });
    let r = rpc_ok(&h, &access, "tools/call", bad).await;
    assert_eq!(r["result"]["isError"], true, "{r}");
    let bad = json!({ "name": "forge_list_alarms", "arguments": { "limit": "lots" } });
    let r = rpc_ok(&h, &access, "tools/call", bad).await;
    assert_eq!(r["result"]["isError"], true, "{r}");

    // Reads never create approvals or jobs.
    assert_eq!(pending(&web).await, 0);
}

#[tokio::test]
async fn lifecycle_tools_are_off_by_default_and_rollouts_always_wait_for_a_person() {
    let names = |list: &Value| -> Vec<String> {
        list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect()
    };
    let service = "01a1d3c4-8250-754a-988c-8474d92c6a86";
    let deploy = json!({ "name": "forge_deploy_release", "arguments": { "service": service, "release": 2 } });

    // Off: not listed, and calling one is an unknown tool.
    let h = start_mcp("auto").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "auto").await;
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    assert!(!names(&list).iter().any(|n| n == "forge_deploy_release"), "{list}");
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": deploy.clone() });
    let r = rpc(&h, Some(&access), call).await;
    let r: Value = r.json().await.unwrap();
    assert!(r.get("error").is_some() || r["result"]["isError"] == true, "{r}");

    // On: listed; a rollout waits for approval even in auto mode, with the
    // release number bound in the stored request.
    let h = start_mcp_with(|c| c.mcp.lifecycle_tools = true).await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "auto").await;
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;

    let lifecycle = ["forge_deploy_release", "forge_rollback_release", "forge_service_instance_action"];

    for n in lifecycle {
        assert!(names(&list).iter().any(|x| x == n), "{n} listed: {list}");
    }

    let r = rpc_ok(&h, &access, "tools/call", deploy).await;
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap_or_else(|| panic!("queued: {r}"));
    let a = approval(&web, id).await;
    assert_eq!(a["request"]["body"], json!({ "release": 2 }), "{a}");
    assert_eq!(a["mfa_required"], true);
    assert_eq!(pending(&web).await, 1);

    // A rollback names its release; no default "the one before".
    let rb = json!({ "name": "forge_rollback_release", "arguments": { "service": service } });
    let r = rpc_ok(&h, &access, "tools/call", rb).await;
    assert_eq!(r["result"]["isError"], true, "{r}");

    // Instances take start, stop and restart only.
    let act = |a: &str| {
        json!({ "name": "forge_service_instance_action",
                "arguments": { "service": service, "node": "01a1d3c4-8250-754a-988c-8474d92c6a87", "action": a } })
    };

    for bad in ["remove", "deploy", "prepare"] {
        let r = rpc_ok(&h, &access, "tools/call", act(bad)).await;
        assert_eq!(r["result"]["isError"], true, "{bad}: {r}");
    }

    // An unknown service is not a known unprotected environment: it waits.
    let r = rpc_ok(&h, &access, "tools/call", act("restart")).await;
    assert!(r["result"]["structuredContent"]["approval_id"].is_string(), "{r}");
    assert_eq!(pending(&web).await, 2);
}

#[tokio::test]
async fn the_console_reads_the_mcp_setup_and_pending_counts() {
    let h = start_mcp("ask").await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "ask").await;
    ask(&h, &access, "forge_refresh_stack").await;
    ask(&h, &access, "forge_refresh_stack").await;

    // The address agents use, and checks made inside Forge only.
    let (s, st) = web.get("/api/v1/mcp/status").await;
    assert_eq!(s, StatusCode::OK, "{st}");
    assert_eq!(st["enabled"], true);
    assert!(st["url"].as_str().unwrap().ends_with("/mcp"), "{st}");
    assert_eq!(st["max_mode"], "ask");
    let check = |id: &str| st["checks"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap().clone();
    assert_eq!(check("enabled")["ok"], true);
    assert_eq!(check("https")["ok"], false, "the test server is plain http");
    assert_eq!(check("reachable_name")["ok"], false, "127.0.0.1 is loopback");

    // The caller's own connection carries its waiting requests.
    let own = st["pending_by_connection"].as_object().unwrap();
    assert_eq!(own.len(), 1, "{st}");
    assert_eq!(own.values().next().unwrap(), 2, "{st}");

    // Administrators also get settings and totals.
    assert_eq!(st["admin"]["active_connections"], 1, "{st}");
    assert_eq!(st["admin"]["pending_approvals"], 2, "{st}");
    assert_eq!(st["admin"]["audit_reads"], true);
    assert_eq!(st["admin"]["lifecycle_tools"], false);
    h.app.stop().await;

    // Without a pinned address there is no URL to copy, and the check says why.
    let h = start_mcp_pinned("ask", false).await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (s, st) = web.get("/api/v1/mcp/status").await;
    assert_eq!(s, StatusCode::OK, "{st}");
    assert!(st["url"].is_null(), "{st}");
    let public = st["checks"].as_array().unwrap().iter().find(|c| c["id"] == "public_url").unwrap().clone();
    assert_eq!(public["ok"], false);
    h.app.stop().await;
}

/// A read-only connection asks for every change tool, the hidden
/// lifecycle ones included, and nothing is queued or run.
#[tokio::test]
async fn read_only_refuses_every_change_tool_and_queues_nothing() {
    let h = start_mcp_with(|c| c.mcp.lifecycle_tools = true).await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let access = connected(&h, &web, "read_only").await;
    let id = "01a1d3c4-8250-754a-988c-8474d92c6a86";
    let calls = [
        json!({ "name": "forge_refresh_stack", "arguments": { "stack": id } }),
        json!({ "name": "forge_stack_service_action",
                "arguments": { "stack": id, "server_id": id, "action": "restart" } }),
        json!({ "name": "forge_cancel_job", "arguments": { "job": id } }),
        json!({ "name": "forge_deploy_stack", "arguments": { "stack": id } }),
        json!({ "name": "forge_service_instance_action",
                "arguments": { "service": id, "node": id, "action": "restart" } }),
        json!({ "name": "forge_deploy_release", "arguments": { "service": id, "release": 1 } }),
        json!({ "name": "forge_rollback_release", "arguments": { "service": id, "release": 1 } }),
    ];

    let jobs = || async {
        let (_, j) = web.get("/api/v1/jobs").await;
        j.as_array().map(Vec::len).or_else(|| j["jobs"].as_array().map(Vec::len)).unwrap_or(0)
    };
    let before = jobs().await;

    // None is listed for a read-only connection.
    let list = rpc_ok(&h, &access, "tools/list", json!({})).await;
    let listed = list["result"]["tools"].to_string();

    for call in &calls {
        let name = call["name"].as_str().unwrap();
        assert!(!listed.contains(&format!("\"{name}\"")), "{name} listed");

        let r = rpc_ok(&h, &access, "tools/call", call.clone()).await;
        assert_eq!(r["result"]["isError"], true, "{name}: {r}");
        assert!(r["result"]["structuredContent"]["approval_id"].is_null(), "{name}: {r}");
    }

    assert_eq!(pending(&web).await, 0);
    assert_eq!(jobs().await, before, "no job ran");
}

/// Headers a client or a hostile proxy controls, naming another host.
const SPOOFED: &[(&str, &str)] = &[
    ("host", "attacker.example"),
    ("x-forwarded-host", "attacker.example"),
    ("x-forwarded-proto", "http"),
    ("x-forwarded-for", "192.0.2.66"),
    ("forwarded", "for=192.0.2.66;host=attacker.example;proto=http"),
];

/// GET `path` with [`SPOOFED`] headers; returns the status and the body.
async fn spoofed_get(h: &Harness, path: &str) -> (StatusCode, String) {
    let mut r = reqwest::Client::new().get(format!("{}{path}", h.base));

    for (k, v) in SPOOFED {
        r = r.header(*k, *v);
    }

    let resp = r.send().await.unwrap();
    let status = resp.status();

    (status, resp.text().await.unwrap())
}

/// Discovery, the `401` challenge and token audiences come from the pinned
/// public address only. Host and forwarded headers never change the
/// issuer, the resource or where a client is sent, and a Forge without a
/// pinned address does not fall back to them.
#[tokio::test]
async fn forwarded_headers_never_change_the_issuer_or_the_resource() {
    // Once from an untrusted peer, once through a proxy Forge trusts.
    pinned_address_wins(start_mcp("auto").await).await;
    pinned_address_wins(start_mcp_with(|c| c.security.trusted_proxies = vec!["127.0.0.1".into()]).await).await;

    // Without a pinned address the headers are not used as one.
    let h = start_mcp_pinned("auto", false).await;
    let mut headers: Vec<(&str, &str)> = SPOOFED.to_vec();
    headers.push(("content-type", "application/json"));

    for path in ["/.well-known/oauth-authorization-server", "/.well-known/oauth-protected-resource/mcp"] {
        let (s, body) = spoofed_get(&h, path).await;
        assert_eq!(s, StatusCode::CONFLICT, "{path}: {body}");
        assert!(!body.contains("attacker.example"), "{path}: {body}");
    }

    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }).to_string();
    let r = raw(&h, None, &headers, body).await;
    assert_eq!(r.status(), StatusCode::CONFLICT);
    h.app.stop().await;
}

/// The checks of [`forwarded_headers_never_change_the_issuer_or_the_resource`]
/// on a Forge with a pinned address.
async fn pinned_address_wins(h: Harness) {
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // Discovery documents name the pinned address.
    for path in ["/.well-known/oauth-authorization-server", "/.well-known/oauth-protected-resource/mcp"] {
        let (s, body) = spoofed_get(&h, path).await;
        assert_eq!(s, StatusCode::OK, "{path}: {body}");
        assert!(!body.contains("attacker.example"), "{path}: {body}");
        assert!(body.contains(&h.base), "{path}: {body}");
    }

    // The challenge points at the pinned metadata.
    let mut headers: Vec<(&str, &str)> = SPOOFED.to_vec();
    headers.push(("content-type", "application/json"));
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }).to_string();
    let r = raw(&h, None, &headers, body).await;
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    let wa = r.headers()["www-authenticate"].to_str().unwrap().to_owned();
    assert!(wa.contains(&h.base) && !wa.contains("attacker.example"), "{wa}");

    // A token for the pinned resource keeps working whatever the headers
    // say, and tool calls still run as its person.
    let access = connected_as(&h, &web, "ask").await;
    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }).to_string();
    let r = raw(&h, Some(&access), &headers, list).await;
    assert_eq!(r.status(), StatusCode::OK);
    let v: Value = r.json().await.unwrap();
    assert!(v["result"]["tools"].as_array().is_some_and(|t| !t.is_empty()), "{v}");
    h.app.stop().await;
}
