//! App store, services, ingest and API keys, and sites.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn app_store_lists_catalog_and_guards_installs() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (s, cat) = admin.get("/api/v1/catalog").await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<&str> = cat["packages"].as_array().unwrap().iter().filter_map(|p| p["id"].as_str()).collect();

    for id in ["php", "postgresql", "redis", "docker", "rustfs", "nginx", "powerdns", "dotnet"] {
        assert!(ids.contains(&id), "{id} missing from catalog");
    }

    assert!(cat["packages"][0].get("recipe").is_none(), "recipes are never sent to clients");

    let id = forge_core::ServerId::new();
    let server = forge_core::model::Server {
        id,
        workspace_id: h.default_org.parse().unwrap(),
        environment_id: None,
        cluster_id: None,
        role: forge_core::model::NodeRole::Worker,
        display_name: None,
        hostname: "db-1".into(),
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
    let req = |params: serde_json::Value| json!({"package": "redis", "version": "distro", "params": params, "server_ids": [id]});
    let (s, _) = admin.post("/api/v1/packages/install", req(json!({"port": "1;id"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "parameters are validated against the catalog");
    let (s, _) = admin.post("/api/v1/packages/install", req(json!({}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "package.manage needs an MFA session");
    let (s, list) = admin.get("/api/v1/installations").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 0, "nothing was recorded for refused requests");
}

#[tokio::test]
async fn services_seal_secrets_and_validate_env() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, ag1) = admin.post("/api/v1/projects", json!({"name": "grp1"})).await;
    let (s, ns) = admin
        .post("/api/v1/environments", json!({"name": "UAT", "cluster_id": cl["id"], "project_id": ag1["id"]}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ns}");
    let body = |env: serde_json::Value| {
        json!({
            "environment_id": ns["id"], "name": "orders-api", "runtime": "systemd",
            "command": "/srv/forge/apps/uat/orders-api/venv/bin/gunicorn app:app",
            "env_files": ["postgresql"], "env": env
        })
    };
    let (s, r) = admin.post("/api/v1/services", body(json!([{"key": "BAD", "value": "a\nb"}]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "line breaks are rejected: {r}");
    let (s, r) = admin.post("/api/v1/services", body(json!([{"key": "1X", "value": "a"}]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{r}");
    let (s, app) = admin
        .post(
            "/api/v1/services",
            body(
                json!([{"key": "MODE", "value": "uat"}, {"key": "API_TOKEN", "value": "s3cr3t-value", "secret": true}]),
            ),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{app}");
    assert_eq!(app["spec"]["environment"], "uat", "environment slug");
    let id = app["id"].as_str().unwrap();
    let (_, got) = admin.get(&format!("/api/v1/services/{id}")).await;
    assert!(!got.to_string().contains("s3cr3t-value"), "secret values never leave the server: {got}");
    assert!(got["env"][1]["sealed"].is_null() && got["env"][1]["secret"] == true);
    let raw: String = sqlx::query_scalar("SELECT env FROM services WHERE id = $1")
        .bind(id)
        .fetch_one(h.app.state.store.pool())
        .await
        .unwrap();
    assert!(!raw.contains("s3cr3t-value"), "sealed at rest");

    // Updating without a value keeps the stored secret.
    let mut upd = body(json!([{"key": "MODE", "value": "uat"}, {"key": "API_TOKEN", "value": null, "secret": true}]));
    upd.as_object_mut().unwrap().remove("name");
    let (s, r) = admin
        .http
        .put(format!("{}/api/v1/services/{id}", h.base))
        .header("X-CSRF-Token", admin.csrf.clone().unwrap())
        .json(&upd)
        .send()
        .await
        .map(|r| (r.status(), ()))
        .unwrap();
    assert_eq!(s, StatusCode::OK, "{r:?}");
    let (s, _) = admin.post(&format!("/api/v1/services/{id}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "no nodes chosen yet");

    // Reveal (lab gap 5a): never with an API key, only after step-up MFA.
    let reveal = format!("/api/v1/services/{id}/env/API_TOKEN/reveal");
    let (_, key) = admin.post("/api/v1/api-keys", json!({"name": "ci", "expires_days": 1})).await;
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = key["secret"].as_str().map(str::to_owned);
    assert_eq!(ci.post(&reveal, json!({})).await.0, StatusCode::FORBIDDEN, "no reveal with an API key");
    let (s, e) = admin.post(&reveal, json!({})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    step_up(&mut admin).await;
    let (s, r) = admin.post(&reveal, json!({})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["value"], "s3cr3t-value", "the update kept the stored secret");
    let missing = format!("/api/v1/services/{id}/env/NOPE/reveal");
    assert_eq!(admin.post(&missing, json!({})).await.0, StatusCode::NOT_FOUND);

    // Every reveal is audited, the value never is.
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    let text = audit.to_string();
    assert!(text.contains("service.env_reveal"));
    assert!(!text.contains("s3cr3t-value"), "no secret in the audit log");
}

/// D-185: ingest keys are kept sealed, so an admin can reveal one (MFA,
/// audited, never with an API key); the token never reaches the audit log.
#[tokio::test]
async fn ingest_keys_can_be_revealed_by_admins() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "logs"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "logs"})).await;
    let (_, env) = admin
        .post("/api/v1/environments", json!({"name": "prod", "cluster_id": cl["id"], "project_id": project["id"]}))
        .await;
    let svc = json!({"environment_id": env["id"], "name": "api", "runtime": "systemd", "command": "python3 app.py"});
    let (s, svc) = admin.post("/api/v1/services", svc).await;
    assert_eq!(s, StatusCode::CREATED, "{svc}");
    let sid = svc["id"].as_str().unwrap();
    let (s, created) = admin.post(&format!("/api/v1/services/{sid}/log-keys"), json!({"name": "api"})).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let token = created["token"].as_str().unwrap().to_owned();
    let reveal = format!("/api/v1/log-keys/{}/reveal", created["key"]["id"].as_str().unwrap());

    let (_, key) = admin.post("/api/v1/api-keys", json!({"name": "ci", "expires_days": 1})).await;
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = key["secret"].as_str().map(str::to_owned);
    assert_eq!(ci.post(&reveal, json!({})).await.0, StatusCode::FORBIDDEN, "no reveal with an API key");
    let (s, e) = admin.post(&reveal, json!({})).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    step_up(&mut admin).await;
    let (s, r) = admin.post(&reveal, json!({})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["token"], token.as_str());

    let raw: Option<String> =
        sqlx::query_scalar("SELECT sealed FROM log_ingest_keys").fetch_one(h.app.state.store.pool()).await.unwrap();
    assert!(raw.is_some_and(|r| !r.contains(&token)), "sealed at rest");
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    let text = audit.to_string();
    assert!(text.contains("service.log_key.reveal") && !text.contains(&token), "audited, without the token");
}

/// The log keys of a service go with it: they send nothing afterwards.
#[tokio::test]
async fn deleting_a_service_ends_its_log_keys() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "logs"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "logs"})).await;
    let (_, env) = admin
        .post("/api/v1/environments", json!({"name": "prod", "cluster_id": cl["id"], "project_id": project["id"]}))
        .await;
    let mut services = Vec::new();

    for name in ["api", "worker"] {
        let body =
            json!({ "environment_id": env["id"], "name": name, "runtime": "systemd", "command": "python3 app.py" });
        let (s, svc) = admin.post("/api/v1/services", body).await;
        assert_eq!(s, StatusCode::CREATED, "{svc}");
        let id = svc["id"].as_str().unwrap().to_owned();
        let (s, key) = admin.post(&format!("/api/v1/services/{id}/log-keys"), json!({ "name": "app" })).await;
        assert_eq!(s, StatusCode::CREATED, "{key}");
        services.push((id, key));
    }

    let known = |key: &serde_json::Value| {
        let (logs, token) = (h.app.state.telemetry_area.logs.clone(), key["token"].as_str().unwrap().to_owned());

        async move { logs.key_for(&token).await.is_ok() }
    };
    let (gone, stays) = (&services[0], &services[1]);
    assert!(known(&gone.1).await && known(&stays.1).await);

    let (s, e) = admin.call(Method::DELETE, &format!("/api/v1/services/{}", gone.0), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
    assert!(!known(&gone.1).await, "the key of the deleted service");
    assert!(known(&stays.1).await, "the key of another service");
    let left: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM log_ingest_keys").fetch_one(h.app.state.store.pool()).await.unwrap();
    assert_eq!(left, 1);
}

/// #13 inventory: keys expire by default, and admins can revoke anyone's.
#[tokio::test]
async fn api_keys_expire_by_default_and_admins_can_revoke_them() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let dev = user_with_role(&h, &admin, "dev@example.com", "developer", &format!("workspace:{}", h.default_org)).await;
    let (_, k) = dev.post("/api/v1/api-keys", json!({"name": "ci"})).await;
    let days = (k["expires_at"].as_i64().unwrap() - k["created_at"].as_i64().unwrap()) / 86_400_000;
    assert_eq!(days, 90, "default expiry: {k}");
    let (_, never) = dev.post("/api/v1/api-keys", json!({"name": "cron", "never_expires": true})).await;
    assert!(never["expires_at"].is_null(), "{never}");
    let dev_id = dev.get("/api/v1/me").await.1["user"]["id"].as_str().unwrap().to_owned();

    // Only platform admins see or revoke another user's keys.
    let other = user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{}", h.default_org)).await;
    assert_eq!(other.get(&format!("/api/v1/users/{dev_id}/api-keys")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        other.call(Method::DELETE, &format!("/api/v1/users/{dev_id}/api-keys"), None).await.0,
        StatusCode::FORBIDDEN
    );
    let (s, list) = admin.get(&format!("/api/v1/users/{dev_id}/api-keys")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert!(!list.to_string().contains("secret_hash"), "no hashes in lists");
    let one = k["id"].as_str().unwrap();

    // No MFA needed to revoke.
    let (s, _) = admin.call(Method::DELETE, &format!("/api/v1/users/{dev_id}/api-keys/{one}"), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, r) = admin.call(Method::DELETE, &format!("/api/v1/users/{dev_id}/api-keys"), None).await;
    assert_eq!((s, r["revoked"].as_u64()), (StatusCode::OK, Some(1)), "{r}");
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = never["secret"].as_str().map(str::to_owned);
    assert_eq!(ci.get("/api/v1/servers").await.0, StatusCode::UNAUTHORIZED, "revoked keys stop working");
}

#[tokio::test]
async fn api_keys_authenticate_without_mfa_powers_and_can_be_revoked() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (s, created) = admin.post("/api/v1/api-keys", json!({"name": "ci", "expires_days": 30})).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let secret = created["secret"].as_str().unwrap().to_owned();
    assert!(secret.starts_with("fk_"));
    let (_, list) = admin.get("/api/v1/api-keys").await;
    assert!(!list.to_string().contains(&secret), "the secret is shown only once");

    let mut ci = Client::anonymous(&h.base);
    ci.bearer = Some(secret.clone());
    assert_eq!(ci.get("/api/v1/servers").await.0, StatusCode::OK);
    assert_eq!(
        ci.post("/api/v1/tenants", json!({"name": "from-ci"})).await.0,
        StatusCode::CREATED,
        "acts as its owner, no CSRF"
    );
    assert_eq!(
        ci.post("/api/v1/api-keys", json!({"name": "more"})).await.0,
        StatusCode::FORBIDDEN,
        "keys cannot mint keys"
    );
    let (_, entries) = admin.get("/api/v1/audit?limit=50").await;
    assert!(entries.to_string().contains("apikey.create"));

    // Settings: managed by admins, readable.
    let (s, _) = ci.call(reqwest::Method::PUT, "/api/v1/settings/company.name", Some(json!({"value": "Acme"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, settings) = ci.get("/api/v1/settings").await;
    assert_eq!(settings["values"][0]["value"], "Acme");

    let id = created["id"].as_str().unwrap();
    let (s, _) = admin.call(reqwest::Method::DELETE, &format!("/api/v1/api-keys/{id}"), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(ci.get("/api/v1/servers").await.0, StatusCode::UNAUTHORIZED, "revoked keys stop working");
}

#[tokio::test]
async fn sites_validate_preview_and_need_mfa_to_apply() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let edge = forge_core::ServerId::new();
    let server = forge_core::model::Server {
        id: edge,
        workspace_id: h.default_org.parse().unwrap(),
        environment_id: None,
        cluster_id: None,
        role: forge_core::model::NodeRole::Worker,
        display_name: None,
        hostname: "edge-1".into(),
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

    // No custom block: saving one needs server.command (MFA), see edge_security.rs.
    let site = json!({"name": "shop", "domains": ["shop.example.com"], "upstreams": ["10.0.0.5:8000"], "edges": [edge],
                      "custom": ""});
    let mut spec = site.clone();
    spec.as_object_mut().unwrap().remove("edges");
    let (s, p) = admin.post("/api/v1/sites/preview", spec).await;
    assert_eq!(s, StatusCode::OK);
    assert!(p["http"].as_str().unwrap().contains("server 10.0.0.5:8000"));
    let mut bad = site.clone();
    bad["custom"] = json!("load_module /tmp/evil.so;");
    assert_eq!(
        admin.post("/api/v1/sites", bad).await.0,
        StatusCode::BAD_REQUEST,
        "code-loading directives are refused"
    );
    let mut bad = site.clone();
    bad["dns"] = json!({"server_id": edge, "zone": "other.org.", "addresses": ["203.0.113.1"]});
    assert_eq!(
        admin.post("/api/v1/sites", bad).await.0,
        StatusCode::BAD_REQUEST,
        "domains must be inside the DNS zone"
    );
    let (s, created) = admin.post("/api/v1/sites", site).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let (s, _) = admin.post(&format!("/api/v1/sites/{}/apply", created["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "proxy.manage needs an MFA session");
}
