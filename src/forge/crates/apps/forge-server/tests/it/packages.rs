//! Package installs and actions: the answers for each refusal, status and
//! body, pinned before the logic moved into `forge_nodes::packages`.

use std::collections::BTreeMap;

use forge_core::model::{AgentStatus, Installation, InstallationStatus, NodeRole, UpdatePolicy};
use forge_core::ports::{InstallationRepository, ServerRepository};
use forge_core::tags::FactsRepository as _;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::api_authz::nodes::test_node;
use crate::common::{ADMIN_EMAIL, Client, PASSWORD, clear_of_step_boundary, start};

/// The problem body the API answers a refusal with.
fn problem(status: StatusCode, code: &str, detail: &str) -> Value {
    json!({
        "type": format!("https://docs.orbyn.dev/errors/{code}"),
        "title": code,
        "status": status.as_u16(),
        "detail": detail,
    })
}

pub(crate) async fn step_up(c: &mut Client) {
    use forge_identity::totp;
    let (_, t) = c.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();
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

pub(crate) fn installation(
    server: &forge_core::model::Server,
    package: &str,
    status: InstallationStatus,
) -> Installation {
    Installation {
        id: forge_core::InstallationId::new(),
        workspace_id: server.workspace_id,
        server_id: server.id,
        package: package.into(),
        version: "distro".into(),
        params: BTreeMap::new(),
        status,
        state: None,
        observed_at: None,
        env: BTreeMap::new(),
        last_job_id: None,
        last_error: None,
        versions: None,
        update_policy: UpdatePolicy::Notify,
        created_at: forge_core::Timestamp(0),
        updated_at: forge_core::Timestamp(0),
    }
}

#[tokio::test]
async fn package_refusals_answer_as_before() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let store = &h.app.state.store;
    let linux = test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Offline);
    store.create_server(&linux).await.unwrap();
    let mut windows = test_node(&h, "win-1", NodeRole::Worker, AgentStatus::Offline);
    windows.os = "windows".into();
    store.create_server(&windows).await.unwrap();
    let bad = |detail: &str| problem(StatusCode::BAD_REQUEST, "bad_request", detail);
    let conflict = |detail: &str| problem(StatusCode::CONFLICT, "conflict", detail);
    let install = |package: &str, nodes: Value| {
        let version = match package {
            "rustfs" => "latest",
            "docker" => "stable",
            _ => "distro",
        };

        json!({ "package": package, "version": version, "server_ids": nodes })
    };
    let unknown = forge_core::ServerId::new();
    let cases = [
        (install("nope", json!([linux.id])), StatusCode::BAD_REQUEST, bad("unknown package `nope`")),
        (install("redis", json!([])), StatusCode::BAD_REQUEST, bad("choose between 1 and 100 nodes")),
        // Authorizing an unknown node finds no node.
        (
            install("redis", json!([unknown])),
            StatusCode::NOT_FOUND,
            problem(StatusCode::NOT_FOUND, "not_found", &format!("server {unknown}")),
        ),
        (install("redis", json!([windows.id])), StatusCode::BAD_REQUEST, bad("Redis does not support windows (win-1)")),
        (
            install("rustfs", json!([linux.id])),
            StatusCode::CONFLICT,
            conflict("RustFS needs Docker Engine on db-1 first"),
        ),
    ];

    for (body, status, want) in &cases {
        let (s, e) = admin.post("/api/v1/packages/install", body.clone()).await;
        assert_eq!(s, *status, "{e}");
        assert_eq!(&e, want);
    }

    // Docker the App Store did not install counts too: the node reports it.
    store.put_facts(linux.id, &json!({ "docker_version": "29.1.0" }), forge_core::Timestamp(1)).await.unwrap();
    let (s, e) = admin.post("/api/v1/packages/install", install("rustfs", json!([linux.id]))).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{e}");

    // A package already busy on the node.
    let busy = installation(&linux, "redis", InstallationStatus::Installing);
    store.put_installation(&busy).await.unwrap();
    let (s, e) = admin.post("/api/v1/packages/install", install("redis", json!([linux.id]))).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("Redis is already installing on db-1"));

    // Actions.
    let path = |id: forge_core::InstallationId| format!("/api/v1/installations/{id}/actions");
    let (s, e) = admin.post(&path(forge_core::InstallationId::new()), json!({ "action": "start" })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(StatusCode::NOT_FOUND, "not_found", "installation not found"));
    let (s, e) = admin.post(&path(busy.id), json!({ "action": "upgrade" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("use POST /installations/{id}/update to update a package"));
    let (s, e) = admin.post(&path(busy.id), json!({ "action": "restart" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("redis is installing; wait for it to finish"));

    // An install that starts answers one entry per node.
    let (s, r) = admin.post("/api/v1/packages/install", install("docker", json!([linux.id]))).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    let started = r.as_array().unwrap();
    assert_eq!(started.len(), 1);
    let mut keys: Vec<&str> = started[0].as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["installation", "job", "server_id"]);
    assert_eq!(started[0]["installation"]["status"], "installing", "{r}");
}

#[tokio::test]
async fn package_update_refusals_answer_as_before() {
    use forge_core::model::PackageVersions;

    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let store = &h.app.state.store;
    let node = test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Offline);
    store.create_server(&node).await.unwrap();
    let bad = |detail: &str| problem(StatusCode::BAD_REQUEST, "bad_request", detail);
    let conflict = |detail: &str| problem(StatusCode::CONFLICT, "conflict", detail);
    let mut inst = installation(&node, "redis", InstallationStatus::Installed);
    store.put_installation(&inst).await.unwrap();
    let update = |id: forge_core::InstallationId| format!("/api/v1/installations/{id}/update");
    let policy = |id: forge_core::InstallationId| format!("/api/v1/installations/{id}/policy");

    let (s, e) = admin.post(&update(forge_core::InstallationId::new()), json!({ "build": "1.0" })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(StatusCode::NOT_FOUND, "not_found", "installation not found"));
    let (s, e) = admin.post(&update(inst.id), json!({ "build": "1.0; rm" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("`1.0; rm` is not a version of Redis distro"));
    let (s, e) = admin.post(&update(inst.id), json!({ "build": "5:7.2.5-1" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("check for updates first"));

    inst.versions = Some(PackageVersions {
        manager: "apt".into(),
        package: "redis-server".into(),
        installed: "5:7.2.4-1".into(),
        candidate: "5:7.2.5-1".into(),
        checked_at: forge_core::Timestamp(1),
        ..PackageVersions::unknown()
    });
    store.put_installation(&inst).await.unwrap();
    let (s, e) = admin.post(&update(inst.id), json!({ "build": "5:7.2.6-1" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("redis-server offers 5:7.2.5-1 on this node, not 5:7.2.6-1; check for updates again"));

    inst.versions.as_mut().unwrap().candidate = "5:7.2.3-1".into();
    store.put_installation(&inst).await.unwrap();
    let (s, e) = admin.post(&update(inst.id), json!({ "build": "5:7.2.3-1" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("5:7.2.3-1 is not newer than the installed 5:7.2.4-1"));

    inst.versions.as_mut().unwrap().candidate = "5:7.2.5-1".into();
    inst.status = InstallationStatus::Restarting;
    store.put_installation(&inst).await.unwrap();
    let (s, e) = admin.post(&update(inst.id), json!({ "build": "5:7.2.5-1" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(e, conflict("redis is restarting; wait for it to finish"));

    // Policy.
    let (s, e) = admin.put(&policy(inst.id), json!({ "update_policy": "always" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("update_policy must be `notify` or `auto_patch`"));
    let (s, e) = admin.put(&policy(forge_core::InstallationId::new()), json!({ "update_policy": "notify" })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(StatusCode::NOT_FOUND, "not_found", "installation not found"));
    let (s, r) = admin.put(&policy(inst.id), json!({ "update_policy": "auto_patch" })).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(
        (r["id"].as_str(), r["update_policy"].as_str()),
        (Some(inst.id.to_string().as_str()), Some("auto_patch"))
    );
}
