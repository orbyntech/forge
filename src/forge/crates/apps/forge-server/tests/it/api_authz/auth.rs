//! Authentication, CSRF, roles, audit, OAuth and security headers.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn version_and_capabilities_are_public() {
    let h = start().await;
    let c = Client::anonymous(&h.base);
    let (s, v) = c.get("/api/version").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["product"], "orbyn-forge");
    assert_eq!(v["api_versions"], json!(["v1"]));
    let (s, caps) = c.get("/api/capabilities").await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<&str> = caps["capabilities"].as_array().unwrap().iter().filter_map(|c| c["id"].as_str()).collect();
    assert!(ids.contains(&"jobs.durable") && ids.contains(&"plugins.wasm"));
}

#[tokio::test]
async fn unauthenticated_requests_are_rejected() {
    let h = start().await;
    let c = Client::anonymous(&h.base);
    assert_eq!(c.get("/api/v1/servers").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(c.post("/api/v1/tenants", json!({"name": "x"})).await.0, StatusCode::UNAUTHORIZED);
    let (s, body) = c.post("/api/v1/auth/login", login_body(&h.base, ADMIN_EMAIL, "wrong password!!").await).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(body["title"], "invalid_credentials");
}

#[tokio::test]
async fn cookie_sessions_require_csrf_for_mutations() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let csrf = admin.csrf.take();
    let (s, _) = admin.post("/api/v1/tenants", json!({"name": "No CSRF"})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "missing CSRF header must be refused");
    admin.csrf = Some("forged".into());
    assert_eq!(admin.post("/api/v1/tenants", json!({"name": "Bad CSRF"})).await.0, StatusCode::FORBIDDEN);
    admin.csrf = csrf;
    assert_eq!(admin.post("/api/v1/tenants", json!({"name": "Good CSRF"})).await.0, StatusCode::CREATED);

    // Safe methods need no CSRF token.
    admin.csrf = None;
    assert_eq!(admin.get("/api/v1/workspace").await.0, StatusCode::OK);
}

#[tokio::test]
async fn roles_are_enforced_at_the_api() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let dev = user_with_role(&h, &admin, "dev@example.com", "developer", &format!("workspace:{}", h.default_org)).await;

    // Allowed: view the deployment's workspace.
    let (s, ws) = dev.get("/api/v1/workspace").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ws["name"], "Default");

    // Denied: admin actions.
    assert_eq!(dev.post("/api/v1/enrollment-tokens", json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(dev.get("/api/v1/audit").await.0, StatusCode::FORBIDDEN);
    assert_eq!(dev.post("/api/v1/tenants", json!({"name": "t"})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(dev.get("/api/v1/plugins").await.0, StatusCode::FORBIDDEN);

    // Denials are audited.
    let (_, entries) = admin.get("/api/v1/audit?limit=200").await;
    let denied = entries.as_array().unwrap().iter().filter(|e| e["outcome"] == "denied").count();
    assert!(denied >= 4, "expected audited denials, got {denied}");
}

#[tokio::test]
async fn org_admin_cannot_escalate() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let mut oa =
        user_with_role(&h, &admin, "oa@example.com", "workspace_admin", &format!("workspace:{}", h.default_org)).await;
    h.app.state.identity.create_account(None, Some("victim@example.com"), "v", PASSWORD).await.unwrap();

    let (s, _) = oa
        .post(
            "/api/v1/role-bindings",
            json!({"email": "victim@example.com", "role": "platform_admin", "scope": "platform:root"}),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = oa
        .post(
            "/api/v1/role-bindings",
            json!({"email": "victim@example.com", "role": "platform_admin", "scope": format!("workspace:{}", h.default_org)}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Granting needs an MFA-verified session (#13 inventory) …
    let grant =
        json!({"email": "victim@example.com", "role": "operator", "scope": format!("workspace:{}", h.default_org)});
    let (s, e) = oa.post("/api/v1/role-bindings", grant.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    let (s, e) =
        admin.post("/api/v1/users", json!({"email": "x@example.com", "display_name": "x", "password": PASSWORD})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    step_up(&mut oa).await;

    // … then granting inside their own org is fine.
    let (s, _) = oa
        .post(
            "/api/v1/role-bindings",
            json!({"email": "victim@example.com", "role": "operator", "scope": format!("workspace:{}", h.default_org)}),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
}

#[tokio::test]
async fn revoking_a_role_takes_effect_immediately() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let auditor = user_with_role(&h, &admin, "aud@example.com", "auditor", "platform:root").await;
    assert_eq!(auditor.get("/api/v1/audit").await.0, StatusCode::OK);
    let (_, bindings) = admin.get("/api/v1/role-bindings").await;
    let me = auditor.get("/api/v1/me").await.1;
    let id = bindings.as_array().unwrap().iter().find(|b| b["user_id"] == me["user"]["id"]).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        admin.call(Method::DELETE, &format!("/api/v1/role-bindings/{id}"), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(auditor.get("/api/v1/audit").await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn mutating_actions_are_audited_and_chain_verifies() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    admin.post("/api/v1/tenants", json!({"name": "Audited"})).await;
    let (_, entries) = admin.get("/api/v1/audit").await;
    let actions: Vec<&str> = entries.as_array().unwrap().iter().filter_map(|e| e["action"].as_str()).collect();

    for expected in ["platform.init", "auth.login", "tenant.create"] {
        assert!(actions.contains(&expected), "missing {expected} in {actions:?}");
    }

    let (s, report) = admin.get("/api/v1/audit/verify").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(report["ok"], true, "{report}");
}

#[tokio::test]
async fn tampered_audit_entry_is_detected_via_api() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    admin.post("/api/v1/tenants", json!({"name": "Evidence"})).await;
    sqlx::query("UPDATE audit_log SET actor = 'user:someone-else' WHERE action = 'tenant.create'")
        .execute(h.app.state.store.pool())
        .await
        .unwrap();
    let (_, report) = admin.get("/api/v1/audit/verify").await;
    assert_eq!(report["ok"], false);
    assert!(report["first_invalid"][1].as_str().unwrap().contains("modified"));
}

#[tokio::test]
async fn oauth_pkce_gives_apps_a_bearer_token() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = forge_identity::pkce::s256_challenge(verifier);
    let redirect = "http://127.0.0.1:53682/callback";
    let url = format!(
        "{}/oauth/authorize?response_type=code&client_id=forge-app&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256&state=xyz",
        h.base,
        url_encode(redirect)
    );
    let resp = admin.http.get(url).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let location = url::Url::parse(resp.headers()["location"].to_str().unwrap()).unwrap();
    let params: std::collections::HashMap<_, _> = location.query_pairs().into_owned().collect();
    assert_eq!(params["state"], "xyz");

    let app = Client::anonymous(&h.base);
    let tokens: serde_json::Value = app
        .http
        .post(format!("{}/oauth/token", h.base))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", params["code"].as_str()),
            ("code_verifier", verifier),
            ("client_id", "forge-app"),
            ("redirect_uri", redirect),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let mut bearer = Client::anonymous(&h.base);
    bearer.bearer = tokens["access_token"].as_str().map(str::to_owned);
    let (s, me) = bearer.get("/api/v1/me").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(me["session_kind"], "bearer");

    // Bearer clients need no CSRF token.
    assert_eq!(bearer.post("/api/v1/tenants", json!({"name": "From App"})).await.0, StatusCode::CREATED);
}

#[tokio::test]
async fn unauthenticated_oauth_authorize_redirects_to_login() {
    let h = start().await;
    let c = Client::anonymous(&h.base);
    let resp = c
        .http
        .get(format!("{}/oauth/authorize?response_type=code&client_id=forge-app&redirect_uri=x&code_challenge=c&code_challenge_method=S256", h.base))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert!(resp.headers()["location"].to_str().unwrap().starts_with("/login?next="));
}

#[tokio::test]
async fn security_headers_are_set() {
    let h = start().await;
    let resp = reqwest::get(format!("{}/api/version", h.base)).await.unwrap();
    let hd = resp.headers();
    assert_eq!(hd["x-content-type-options"], "nosniff");
    assert_eq!(hd["x-frame-options"], "DENY");
    assert!(hd.contains_key("content-security-policy"));
}

fn url_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
