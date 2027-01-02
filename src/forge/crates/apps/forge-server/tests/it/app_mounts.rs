//! Service containers: host bind mounts outside the app's own folder and
//! the node's approved file roots need `stack.privileged` (administrators,
//! MFA), like compose stacks. A plain deploy cannot mount `/var/spool/cron`,
//! `/home` or another environment's app folder (security regression).

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

async fn step_up(c: &mut Client) {
    use forge_identity::totp;
    let (_, t) = c.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    let code = |offset: i64| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        format!("{:06}", totp::code_at(&secret, i64::try_from(now).unwrap() + offset))
    };
    clear_of_step_boundary().await;
    let enroll = json!({"password": PASSWORD, "secret": t["secret"], "code": code(-30)});
    let (s, _) = c.post("/api/v1/auth/totp/confirm", enroll).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, r) = c.post("/api/v1/auth/step-up", json!({"code": code(0)})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    c.csrf = r["csrf_token"].as_str().map(str::to_owned);
}

async fn node(h: &Harness) -> forge_core::ServerId {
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

    id
}

/// A container app named `name` with `volume`, placed on `server`.
async fn app(c: &Client, ns: &Value, name: &str, volume: &str, server: forge_core::ServerId) -> String {
    let (s, app) = c
        .post(
            "/api/v1/services",
            json!({
                "environment_id": ns["id"], "name": name, "runtime": "container",
                "image": "nginx:1.27", "volumes": [volume],
            }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{app}");
    let id = app["id"].as_str().unwrap().to_owned();
    let (s, r) = c.put(&format!("/api/v1/services/{id}/instances"), json!([{"server_id": server}])).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    id
}

async fn job_payload(h: &Harness, job: &str) -> Value {
    let raw: String = sqlx::query_scalar("SELECT payload FROM jobs WHERE id = $1")
        .bind(job)
        .fetch_one(h.app.state.store.pool())
        .await
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[tokio::test]
async fn mounts_outside_the_app_folder_need_stack_privileged_with_mfa() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, ag1) = admin.post("/api/v1/projects", json!({"name": "grp1"})).await;
    let (s, ns) = admin
        .post("/api/v1/environments", json!({"name": "uat", "cluster_id": cl["id"], "project_id": ag1["id"]}))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ns}");
    let server = node(&h).await;

    // Paths the system-path deny-list does not cover, but that lead to root
    // on the node or to another tenant's data.
    let escalations =
        ["/var/spool/cron:/c", "/var/lib/dpkg:/d", "/home:/h", "/srv/forge/apps/prod/db/data:/d", "/opt/vendor:/o"];

    for (n, v) in escalations.iter().enumerate() {
        let id = app(&admin, &ns, &format!("esc-{n}"), v, server).await;

        // Deploy to every placement, and the per-node deploy action.
        let (s, r) = admin.post(&format!("/api/v1/services/{id}/deploy"), json!({})).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{v}: a deploy without MFA may not mount it: {r}");
        let (s, r) =
            admin.post(&format!("/api/v1/services/{id}/instances/{server}/actions"), json!({"action": "deploy"})).await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{v}: {r}");
    }

    // System paths stay refused for everyone, at save time.
    let (s, r) = admin
        .post(
            "/api/v1/services",
            json!({"environment_id": ns["id"], "name": "etc", "runtime": "container", "image": "nginx:1.27", "volumes": ["/etc:/e"]}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{r}");

    // The app's own folder is a plain deploy: no MFA, no privileged mounts.
    let own = app(&admin, &ns, "web", "/srv/forge/apps/uat/web/data:/data", server).await;
    let (s, jobs) = admin.post(&format!("/api/v1/services/{own}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let p = job_payload(&h, jobs[0]["id"].as_str().unwrap()).await;
    assert_eq!(p["privileged_mounts"], json!([]), "{p}");

    // An administrator with MFA may: the job carries the mounts, so it
    // re-authorizes stack.privileged at every step, and the audit names them.
    step_up(&mut admin).await;
    let id = app(&admin, &ns, "cron", "/var/spool/cron:/c", server).await;
    let (s, jobs) = admin.post(&format!("/api/v1/services/{id}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let p = job_payload(&h, jobs[0]["id"].as_str().unwrap()).await;
    assert_eq!(p["privileged_mounts"], json!(["/var/spool/cron:/c"]), "{p}");
    let (_, audit) = admin.call(Method::GET, "/api/v1/audit?action=service.deploy", None).await;
    assert!(audit.to_string().contains("/var/spool/cron:/c"), "{audit}");
}

/// Turns MFA on or off for the running server, as the console does.
async fn require_mfa(h: &Harness, on: bool) {
    let state = &h.app.state;
    let admin =
        forge_core::ports::UserRepository::find_user_by_email(&state.store, ADMIN_EMAIL).await.unwrap().unwrap();
    state.sign_in.mfa_policy.set(&admin, on, state.clock.now()).await.unwrap();
}

/// Deploys service `id` as `c` and marks its job done, as a node would.
async fn deployed(h: &Harness, c: &Client, id: &str) {
    let (s, jobs) = c.post(&format!("/api/v1/services/{id}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    sqlx::query("UPDATE jobs SET status = 'succeeded' WHERE id = $1")
        .bind(jobs[0]["id"].as_str().unwrap())
        .execute(h.app.state.store.pool())
        .await
        .unwrap();
}

/// Whether the first approval of service `id` is verified, and whether it counts.
async fn approval(c: &Client, id: &str) -> (Option<bool>, Option<bool>) {
    let (_, a) = c.get(&format!("/api/v1/services/{id}/privileged-approvals")).await;

    (a[0]["verified"].as_bool(), a[0]["current"].as_bool())
}

/// D-302: an approval made while MFA was off lets a webhook deploy only
/// until MFA is required; one with a verified factor keeps working.
#[tokio::test]
async fn an_approval_without_a_factor_ends_when_mfa_is_required() {
    let h = start_configured(|c| c.security.require_mfa = false).await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "grp1"})).await;
    let (_, ns) = admin
        .post("/api/v1/environments", json!({"name": "uat", "cluster_id": cl["id"], "project_id": project["id"]}))
        .await;
    let server = node(&h).await;
    let id = app(&admin, &ns, "web", "/opt/vendor:/o", server).await;
    let hook = json!({"name": "ci", "target": {"kind": "service", "id": id}});
    let (s, hook) = admin.post("/api/v1/webhooks", hook).await;
    assert_eq!(s, StatusCode::CREATED, "{hook}");
    let path = format!("{}/hooks/{}", h.base, hook["token"].as_str().unwrap());
    let deliver = || async { reqwest::Client::new().post(&path).body("{}").send().await.unwrap().status() };

    // MFA off: the password-only session approves, and the webhook reuses it.
    deployed(&h, &admin, &id).await;
    assert_eq!(approval(&admin, &id).await, (Some(false), Some(true)));
    assert_eq!(deliver().await, StatusCode::ACCEPTED);

    // MFA on: that approval no longer counts.
    step_up(&mut admin).await;
    require_mfa(&h, true).await;
    assert_eq!(approval(&admin, &id).await, (Some(false), Some(false)));
    assert_eq!(deliver().await, StatusCode::FORBIDDEN);

    // A deploy from a verified session replaces it.
    deployed(&h, &admin, &id).await;
    assert_eq!(approval(&admin, &id).await, (Some(true), Some(true)));
    assert_eq!(deliver().await, StatusCode::ACCEPTED);

    // The list tells a person's factor from an elevated key (D-306).
    let list = format!("/api/v1/services/{id}/privileged-approvals");
    assert_eq!(admin.get(&list).await.1[0]["proof"], "factor");
    let (_, key) = admin.post("/api/v1/api-keys", json!({ "name": "ci", "elevated": true })).await;
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = key["secret"].as_str().map(str::to_owned);
    deployed(&h, &ci, &id).await;
    let (_, a) = admin.get(&list).await;
    assert_eq!((&a[0]["proof"], &a[0]["verified"]), (&json!("elevated_token"), &json!(true)), "{a}");
}

/// D-306: with a limit, a webhook reuses an approval only that long.
#[tokio::test]
async fn an_approval_expires_for_webhooks_when_a_limit_is_set() {
    let h = start_configured(|c| {
        c.security.require_mfa = false;
        c.security.privileged_approval_days = 7;
    })
    .await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "grp1"})).await;
    let (_, ns) = admin
        .post("/api/v1/environments", json!({"name": "uat", "cluster_id": cl["id"], "project_id": project["id"]}))
        .await;
    let server = node(&h).await;
    let id = app(&admin, &ns, "web", "/opt/vendor:/o", server).await;
    let (_, hook) =
        admin.post("/api/v1/webhooks", json!({"name": "ci", "target": {"kind": "service", "id": id}})).await;
    let path = format!("{}/hooks/{}", h.base, hook["token"].as_str().unwrap());
    let deliver = || async { reqwest::Client::new().post(&path).body("{}").send().await.unwrap().status() };
    let list = format!("/api/v1/services/{id}/privileged-approvals");
    let week = 7 * 24 * 3_600_000;

    deployed(&h, &admin, &id).await;
    let (_, a) = admin.get(&list).await;
    let at = a[0]["at"].as_i64().unwrap();
    assert_eq!((a[0]["expires_at"].as_i64(), &a[0]["current"]), (Some(at + week), &json!(true)), "{a}");
    assert_eq!(deliver().await, StatusCode::ACCEPTED);

    // A week later.
    sqlx::query("UPDATE settings SET value = REPLACE(value, $1, $2) WHERE key LIKE 'service.privileged_approval.%'")
        .bind(format!("\"at\":{at}"))
        .bind(format!("\"at\":{}", at - week))
        .execute(h.app.state.store.pool())
        .await
        .unwrap();
    assert_eq!(admin.get(&list).await.1[0]["current"], false);
    assert_eq!(deliver().await, StatusCode::FORBIDDEN);

    // Deploying by hand approves it again.
    deployed(&h, &admin, &id).await;
    assert_eq!(deliver().await, StatusCode::ACCEPTED);
}
