//! Ordinary deploys that follow the release strategy (D-313), and the
//! container name that the first side-by-side release takes away (D-314).

use std::sync::atomic::Ordering;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;
use crate::rollout_slots::{Node, blue_green, copies, finished, listed};

/// A container service `web` with a port, a limit and a variable.
async fn web(admin: &Client, server: forge_core::ServerId) -> (String, String) {
    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, project) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let env = json!({ "name": "web-prod", "cluster_id": cl["id"], "project_id": project["id"] });
    let (s, env) = admin.post("/api/v1/environments", env).await;
    assert_eq!(s, StatusCode::CREATED, "{env}");
    let id = service(admin, "web", &env["id"], json!([{ "key": "MODE", "value": "fast" }])).await;
    let (s, r) = admin.put(&format!("/api/v1/services/{id}/instances"), json!([{ "server_id": server }])).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    (id, env["id"].as_str().unwrap().to_owned())
}

async fn service(admin: &Client, name: &str, env: &Value, vars: Value) -> String {
    let body = json!({
        "environment_id": env, "name": name, "runtime": "container", "image": "nginx:1.27",
        "ports": ["8080:80"], "memory_mb": 256, "env": vars,
    });
    let (s, app) = admin.post("/api/v1/services", body).await;
    assert_eq!(s, StatusCode::CREATED, "{app}");

    app["id"].as_str().unwrap().to_owned()
}

/// Routes `web.example.com` to the service.
async fn endpoint(admin: &Client, app: &str, server: forge_core::ServerId) -> String {
    let site = json!({
        "name": "web", "domains": ["web.example.com"], "edges": [server],
        "targets": [{ "kind": "app", "service_id": app, "port": 8080 }],
    });
    let (s, created) = admin.post("/api/v1/sites", site).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");

    created["id"].as_str().unwrap().to_owned()
}

async fn view(admin: &Client, app: &str) -> Value {
    admin.get(&format!("/api/v1/services/{app}")).await.1
}

/// A webhook that sets the tag, as a pipeline calls it.
struct Hook {
    url: String,
    key: ring::hmac::Key,
    base: String,
}

impl Hook {
    async fn new(admin: &Client, base: &str, app: &str) -> Self {
        let body = json!({ "name": "ci", "target": { "kind": "service", "id": app }, "signature": "github", "tag_pattern": "v*" });
        let (s, minted) = admin.post("/api/v1/webhooks", body).await;
        assert_eq!(s, StatusCode::CREATED, "{minted}");
        let secret = minted["secret"].as_str().unwrap();

        Self {
            url: format!("/hooks/{}", minted["token"].as_str().unwrap()),
            key: ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes()),
            base: base.to_owned(),
        }
    }

    async fn call(&self, tag: &str) -> (StatusCode, Value) {
        let body = json!({ "tag": tag }).to_string();
        let mac = hex::encode(ring::hmac::sign(&self.key, body.as_bytes()).as_ref());
        let r = reqwest::Client::new()
            .post(format!("{}{}", self.base, self.url))
            .header("x-hub-signature-256", format!("sha256={mac}"))
            .body(body)
            .send()
            .await
            .unwrap();
        let s = r.status();

        (s, r.json().await.unwrap_or(Value::Null))
    }

    /// The answer of `status_url` once `done` says so; every answer before
    /// it must be `running`.
    async fn status(&self, called: &Value, done: impl Fn(&str) -> bool) -> String {
        let url = format!("{}{}", self.base, called["status_url"].as_str().unwrap());
        let deadline = std::time::Instant::now() + Duration::from_secs(45);

        loop {
            let v: Value = reqwest::get(&url).await.unwrap().json().await.unwrap();
            let status = v["status"].as_str().unwrap().to_owned();
            if done(&status) {
                return status;
            }

            assert!(["queued", "running"].contains(&status.as_str()), "{v}");
            assert!(std::time::Instant::now() < deadline, "{v}");

            // The hook's address is rate limited.
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
    }
}

const ENDED: fn(&str) -> bool = |s| !["queued", "running"].contains(&s);

#[tokio::test]
async fn a_webhook_rolls_out_the_new_tag_and_its_status_follows_the_rollout() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, _) = web(&admin, server).await;
    let node = Node::play(&h, server);
    let hook = Hook::new(&admin, &h.base, &app).await;

    // New services wait for an endpoint; until then a deploy is in place.
    let before = view(&admin, &app).await;
    let defaults = json!({
        "mode": "auto", "active": false, "strategy": "rolling", "chosen": false,
        "startup_timeout_secs": 300, "stabilization_secs": 5, "drain_secs": 10,
    });
    assert_eq!(before["deploy_strategy"], defaults);
    endpoint(&admin, &app, server).await;
    assert_eq!(view(&admin, &app).await["deploy_strategy"]["active"], true);

    // `running` until the new copy is ready and has the traffic.
    let (s, called) = hook.call("v2").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{called}");
    hook.status(&called, |s| s == "running").await;
    listed(&admin, &app, "the new copy", |a| copies(a).iter().any(|c| c.0 == "a" && c.2 == 0)).await;
    assert_eq!(hook.status(&called, |_| true).await, "running", "the new copy is not ready");
    let (s, e) = hook.call("v3").await;
    assert_eq!(s, StatusCode::CONFLICT, "one rollout at a time: {e}");

    node.ready.store(true, Ordering::SeqCst);
    assert_eq!(hook.status(&called, ENDED).await, "succeeded");
    let after = view(&admin, &app).await;
    assert_eq!(copies(&after), [("a", 1, 100, "ready")], "{after}");
    assert_eq!(after["spec"]["image"], "nginx:v2");

    for kept in ["ports", "memory_mb"] {
        assert_eq!(after["spec"][kept], before["spec"][kept], "{kept}");
    }

    assert_eq!(after["env"], before["env"]);

    // A release that fails: the pipeline reads `failed`, and the release
    // before it keeps serving.
    node.broken.store(true, Ordering::SeqCst);
    let (s, called) = hook.call("v4").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{called}");
    assert_eq!(hook.status(&called, ENDED).await, "failed");
    let after = listed(&admin, &app, "one copy", |a| copies(a).len() == 1).await;
    assert_eq!(copies(&after), [("a", 1, 100, "ready")]);
}

#[tokio::test]
async fn a_strategy_that_cannot_run_is_refused_not_replaced_in_place() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, _) = web(&admin, server).await;
    let node = Node::play(&h, server);
    let hook = Hook::new(&admin, &h.base, &app).await;
    let setting = format!("/api/v1/services/{app}/deploy-strategy");

    let (s, e) = admin.put(&setting, json!({ "follow": true })).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    assert!(e.to_string().contains("endpoint"), "{e}");

    let site = endpoint(&admin, &app, server).await;
    let (s, v) = admin.put(&setting, json!({ "follow": true })).await;
    assert_eq!((s, &v["mode"], &v["active"]), (StatusCode::OK, &json!("on"), &json!(true)), "{v}");

    // The endpoint goes: the switch stays on, so nothing is deployed.
    let (s, e) = admin.call(reqwest::Method::DELETE, &format!("/api/v1/sites/{site}"), None).await;
    assert!(s.is_success(), "{e}");
    let (s, e) = hook.call("v2").await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    assert!(e.to_string().contains("endpoint"), "{e}");
    let (s, e) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    assert_eq!(view(&admin, &app).await["spec"]["image"], "nginx:1.27", "a refused webhook changes nothing");
    assert!(node.seen.lock().unwrap().iter().all(|(a, _)| a != "deploy"));

    // Off: a deploy replaces the copy in place again.
    let (s, v) = admin.put(&setting, json!({ "follow": false })).await;
    assert_eq!((s, &v["active"]), (StatusCode::OK, &json!(false)), "{v}");
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
}

#[tokio::test]
async fn a_container_name_others_use_needs_a_confirmation() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, env) = web(&admin, server).await;
    let url = json!([{ "key": "WEB_URL", "value": "http://forge-app-web-prod-web:80/" }]);
    service(&admin, "worker", &json!(env), url).await;
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);

    // It runs under its own name first.
    let deploy = format!("/api/v1/services/{app}/deploy");
    let (s, jobs) = admin.post(&deploy, json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let done = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!(done["status"], "succeeded", "{done}");
    endpoint(&admin, &app, server).await;

    // A pipeline never reads the plan, so every way in refuses.
    let setting = format!("/api/v1/services/{app}/deploy-strategy");

    for (s, e) in [
        admin.put(&setting, json!({ "follow": true })).await,
        admin.post(&deploy, json!({})).await,
        admin.post("/api/v1/deployments", blue_green("nginx:1.28")).await,
    ] {
        assert_eq!((s, &e["title"]), (StatusCode::CONFLICT, &json!("container_name_in_use")), "{e}");
        assert!(e.to_string().contains("worker"), "it names the service: {e}");
    }

    let (s, plan) = admin.post("/api/v1/deployments/plan", blue_green("nginx:1.28")).await;
    assert_eq!(s, StatusCode::OK, "{plan}");
    assert!(plan["notes"].to_string().contains("worker"), "{plan}");

    // Confirmed: it goes on, with the image given beside the document.
    let mut doc = blue_green("nginx:1.28");
    doc["allow_name_change"] = json!(true);
    doc["image"] = json!("nginx:1.29");
    let (s, started) = admin.post("/api/v1/deployments", doc).await;
    assert!(s.is_success(), "{started}");
    let d = finished(&admin, &started).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert_eq!(view(&admin, &app).await["spec"]["image"], "nginx:1.29");

    // The name is gone now, so later releases need no confirmation.
    let (s, started) = admin.post("/api/v1/deployments", blue_green("nginx:1.30")).await;
    assert!(s.is_success(), "{started}");
    finished(&admin, &started).await;
}

/// After an in-place deploy of something else, no release describes the
/// copy, so the last release is one to go back to.
#[tokio::test]
async fn an_in_place_deploy_leaves_an_honest_record() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, env) = web(&admin, server).await;
    let site = endpoint(&admin, &app, server).await;
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);

    let (s, started) = admin.post("/api/v1/deployments", blue_green("nginx:1.28")).await;
    assert!(s.is_success(), "{started}");
    assert_eq!(finished(&admin, &started).await["state"], "succeeded");
    let (s, v) = admin.put(&format!("/api/v1/services/{app}/deploy-strategy"), json!({ "follow": false })).await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let deploy = async |admin: &Client| {
        let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
        assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
        let done = wait_job(admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
        assert_eq!(done["status"], "succeeded", "{done}");
    };

    // The same definition is still release 1.
    deploy(&admin).await;
    let same = view(&admin, &app).await;
    assert_eq!(copies(&same), [("a", 1, 100, "ready")], "{same}");

    let edit = json!({
        "environment_id": env, "name": "web", "runtime": "container", "image": "nginx:hotfix",
        "ports": ["8080:80"], "version": same["version"],
    });
    let (s, e) = admin.put(&format!("/api/v1/services/{app}"), edit).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    deploy(&admin).await;
    let changed = view(&admin, &app).await;
    assert_eq!(copies(&changed), [("a", 0, 100, "ready")], "{changed}");

    let (s, back) = admin.post(&format!("/api/v1/services/{app}/rollback"), json!({})).await;
    assert!(s.is_success(), "{back}");
    let d = finished(&admin, &back).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert_eq!(view(&admin, &app).await["spec"]["image"], "nginx:1.28");
    assert!(!site.is_empty());
}

/// A rollout from a verified session approves the privileged settings, so a
/// webhook may roll out the next tag without a second factor.
#[tokio::test]
async fn a_rollout_approves_privileged_settings_for_the_webhook() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, env) = web(&admin, server).await;
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);
    let before = view(&admin, &app).await;
    let edit = json!({
        "environment_id": env, "name": "web", "runtime": "container", "image": "nginx:1.27",
        "ports": ["8080:80"], "volumes": ["/opt/vendor:/vendor:ro"], "version": before["version"],
    });
    let (s, e) = admin.put(&format!("/api/v1/services/{app}"), edit).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    endpoint(&admin, &app, server).await;
    let hook = Hook::new(&admin, &h.base, &app).await;

    let (s, e) = hook.call("v2").await;
    assert_eq!(s, StatusCode::FORBIDDEN, "nobody approved it yet: {e}");

    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    assert_eq!(jobs[0]["kind"], "deploy.rollout", "{jobs}");
    let done = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!(done["status"], "succeeded", "{done}");

    let (s, called) = hook.call("v3").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{called}");
    assert_eq!(hook.status(&called, ENDED).await, "succeeded");
    assert_eq!(view(&admin, &app).await["spec"]["image"], "nginx:v3");
}

/// A services file that changes such a service rolls the change out.
#[tokio::test]
async fn a_services_file_rolls_out_a_change() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, env) = web(&admin, server).await;
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);
    let (_, clusters) = admin.get("/api/v1/clusters").await;
    let join = json!({ "cluster_id": clusters[0]["id"] });
    let (s, e) = admin.call(reqwest::Method::PATCH, &format!("/api/v1/servers/{server}"), Some(join)).await;
    assert!(s.is_success(), "{e}");
    endpoint(&admin, &app, server).await;

    let (s, exported) = admin.get(&format!("/api/v1/services/{app}/export")).await;
    assert_eq!(s, StatusCode::OK, "{exported}");
    let file = exported["yaml"].as_str().unwrap().replace("nginx:1.27", "nginx:1.28");
    let (s, applied) = admin.post("/api/v1/services/apply", json!({ "environment_id": env, "file": file })).await;
    assert_eq!(s, StatusCode::OK, "{applied}");
    assert_eq!(applied["jobs"].as_array().map(Vec::len), Some(1), "{applied}");
    let done = wait_job(&admin, applied["jobs"][0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!((&done["kind"], &done["status"]), (&json!("deploy.rollout"), &json!("succeeded")), "{done}");

    let after = view(&admin, &app).await;
    assert_eq!(copies(&after), [("a", 1, 100, "ready")], "{after}");
    assert_eq!(after["spec"]["image"], "nginx:1.28");
}

#[tokio::test]
async fn a_picked_strategy_is_used_and_kept() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (app, _) = web(&admin, server).await;
    let setting = format!("/api/v1/services/{app}/deploy-strategy");

    // Without an endpoint nothing uses it yet, so it is only stored.
    let (s, v) = admin.put(&setting, json!({ "strategy": "blue-green" })).await;
    assert_eq!((s, &v["mode"], &v["active"]), (StatusCode::OK, &json!("auto"), &json!(false)), "{v}");
    assert_eq!((&v["strategy"], &v["chosen"]), (&json!("blue-green"), &json!(true)), "{v}");

    for bad in [json!({}), json!({ "strategy": "sideways" }), json!({ "drain_secs": 9_999 })] {
        let (s, e) = admin.put(&setting, bad).await;
        assert!(s.is_client_error(), "{e}");
    }

    // The switch alone keeps it, and a deploy uses it.
    endpoint(&admin, &app, server).await;
    let (s, v) = admin.put(&setting, json!({ "follow": true })).await;
    assert_eq!((s, &v["active"], &v["strategy"]), (StatusCode::OK, &json!(true), &json!("blue-green")), "{v}");
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let (_, made) = admin.get(&format!("/api/v1/services/{app}/deployments")).await;
    assert_eq!(made[0]["strategy"], "blue-green", "{made}");

    // A timing alone changes only that.
    let (_, v) = admin.put(&setting, json!({ "drain_secs": 3 })).await;
    assert_eq!(
        (&v["drain_secs"], &v["stabilization_secs"], &v["strategy"]),
        (&json!(3), &json!(5), &json!("blue-green"))
    );

    // The pick wins over the last release's, without touching the switch.
    let (_, v) = admin.put(&setting, json!({ "strategy": "recreate" })).await;
    assert_eq!((&v["mode"], &v["strategy"]), (&json!("on"), &json!("recreate")), "{v}");
}
