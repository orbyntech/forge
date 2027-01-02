//! What a failed release of a service that is replaced in place leaves
//! behind: the release before comes back by itself, unless a document said
//! no, and nothing is rolled back when the old copy never stopped.

use std::sync::atomic::Ordering;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;
use crate::rollout_slots::{Node, copies, finished, listed};

struct Worker {
    _h: Harness,
    admin: Client,
    node: Node,
    app: String,
    env: Value,
}

/// A service without ports that releases with `recreate`, live as release 1.
async fn worker() -> Worker {
    let h = start_with(|c| c.alerts.evaluate_interval_ms = 100).await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (_, cluster) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, project) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let env = json!({ "name": "shop-prod", "cluster_id": cluster["id"], "project_id": project["id"] });
    let (s, env) = admin.post("/api/v1/environments", env).await;
    assert_eq!(s, StatusCode::CREATED, "{env}");
    let new = json!({
        "environment_id": env["id"], "name": "worker", "runtime": "container", "image": "shop/worker:1",
    });
    let (s, app) = admin.post("/api/v1/services", new).await;
    assert_eq!(s, StatusCode::CREATED, "{app}");
    let app = app["id"].as_str().unwrap().to_owned();
    let (s, r) = admin.put(&format!("/api/v1/services/{app}/instances"), json!([{ "server_id": server }])).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);

    let pick = json!({ "follow": true, "strategy": "recreate", "startup_timeout_secs": 1, "stabilization_secs": 0 });
    let (s, v) = admin.put(&format!("/api/v1/services/{app}/deploy-strategy"), pick).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let w = Worker { _h: h, admin, node, app, env: env["id"].clone() };
    let first = w.deploy().await;
    assert_eq!((&first["state"], &first["release_number"]), (&json!("succeeded"), &json!(1)), "{first}");

    w
}

impl Worker {
    async fn view(&self) -> Value {
        listed(&self.admin, &self.app, "listed", |_| true).await
    }

    async fn deployments(&self) -> Vec<Value> {
        let (s, list) = self.admin.get(&format!("/api/v1/services/{}/deployments", self.app)).await;
        assert_eq!(s, StatusCode::OK, "{list}");

        list.as_array().unwrap().clone()
    }

    async fn edit_image(&self, image: &str) {
        let edit = json!({
            "environment_id": self.env, "name": "worker", "runtime": "container", "image": image,
            "version": self.view().await["version"],
        });
        let (s, e) = self.admin.put(&format!("/api/v1/services/{}", self.app), edit).await;
        assert_eq!(s, StatusCode::OK, "{e}");
    }

    /// Deploys the definition and returns the deployment once it has ended.
    async fn deploy(&self) -> Value {
        let (s, jobs) = self.admin.post(&format!("/api/v1/services/{}/deploy", self.app), json!({})).await;
        assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
        let id = jobs[0]["id"].as_str().unwrap();
        wait_job(&self.admin, id, Duration::from_secs(60)).await;
        let made = self.deployments().await.into_iter().find(|d| d["job_id"] == json!(id)).unwrap();

        finished(&self.admin, &json!({ "deployment": made })).await
    }

    fn says(d: &Value, text: &str) -> bool {
        d["events"].as_array().unwrap().iter().any(|e| e["message"].as_str().unwrap().contains(text))
    }
}

#[tokio::test]
async fn a_failed_recreate_goes_back_to_the_release_before() {
    let w = worker().await;
    w.edit_image("shop/worker:bad").await;
    w.node.ready.store(false, Ordering::SeqCst);

    // The new copy never becomes ready; the one before does once it is back.
    let ready = w.node.ready.clone();
    let seen = w.node.seen.clone();
    let deploys = move || seen.lock().unwrap().iter().filter(|(a, _)| a == "deploy").count();
    let before = deploys();
    let back = tokio::spawn(async move {
        let deadline = std::time::Instant::now() + Duration::from_secs(45);

        while deploys() < before + 2 && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        ready.store(true, Ordering::SeqCst);
    });

    let failed = w.deploy().await;
    assert_eq!(failed["state"], "rolled_back", "{failed}");
    back.await.unwrap();

    let newest = w.deployments().await[0].clone();
    assert_eq!((&newest["kind"], &newest["release_number"]), (&json!("auto_rollback"), &json!(1)), "{newest}");
    let done = finished(&w.admin, &json!({ "deployment": newest })).await;
    assert_eq!(done["state"], "succeeded", "{done}");

    let app = w.view().await;
    assert_eq!(app["spec"]["image"], "shop/worker:1", "the definition too: {app}");
    assert_eq!(copies(&app), [("", 1, 100, "ready")], "{app}");
}

#[tokio::test]
async fn an_image_that_cannot_be_pulled_leaves_the_running_copy_alone() {
    let w = worker().await;
    w.edit_image("shop/worker:missing").await;
    w.node.broken.store(true, Ordering::SeqCst);

    let failed = w.deploy().await;
    assert_eq!(failed["state"], "failed", "{failed}");
    assert!(Worker::says(&failed, "was not touched and still runs"), "{failed}");
    assert!(Worker::says(&failed, "the next deploy tries it again"), "{failed}");
    assert_eq!(w.deployments().await.len(), 2, "a rollback would only restart it");

    let app = w.view().await;
    assert_eq!(copies(&app), [("", 1, 100, "ready")], "{app}");
    assert_eq!(app["instances"][0]["status"], "deployed", "{app}");

    // The same answer once the old container is gone: now it goes back.
    *w.node.state.lock().unwrap() = "not-deployed";
    let failed = w.deploy().await;
    assert_eq!(failed["state"], "rolled_back", "{failed}");
}

#[tokio::test]
async fn a_document_can_turn_the_way_back_off_for_good() {
    let w = worker().await;
    let doc = json!({
        "apiVersion": "forge/v1", "kind": "Deployment",
        "metadata": { "name": "worker", "environment": "shop-prod" },
        "spec": {
            "runtime": "container", "artifact": { "image": "shop/worker:2" }, "strategy": { "type": "recreate" },
            "health": { "startupTimeout": "1s", "stabilizationPeriod": "0s" }, "rollback": { "automatic": false },
        },
    });
    let (s, started) = w.admin.post("/api/v1/deployments", json!({ "yaml": doc.to_string() })).await;
    assert!(s.is_success(), "{started}");
    assert_eq!(finished(&w.admin, &started).await["state"], "succeeded");

    w.edit_image("shop/worker:bad").await;
    w.node.ready.store(false, Ordering::SeqCst);
    let failed = w.deploy().await;
    assert_eq!(failed["state"], "failed", "{failed}");
    assert!(Worker::says(&failed, "automatic rollback is off for this release"), "{failed}");
    assert_eq!(w.deployments().await.len(), 3);
}

/// D-360: the copy that serves stays `deployed` when a release cannot start
/// next to it, so the failure is the service's.
#[tokio::test]
async fn a_failed_release_raises_an_alarm_while_the_old_copy_serves() {
    let w = worker().await;
    let rule = json!({
        "name": "Deployment failed", "severity": "major", "scope": { "kind": "services" }, "subject": "app.deploy.status",
        "spec": { "trigger": { "kind": "state_in", "states": ["failed"] }, "mode": { "mode": "immediate" },
                  "recovery": { "hold_ms": 0 } },
    });
    let (s, rule) = w.admin.post("/api/v1/alert-rules", rule).await;
    assert_eq!(s, StatusCode::CREATED, "{rule}");
    let firing = async |want: usize| {
        let end = std::time::Instant::now() + Duration::from_secs(30);

        loop {
            let (_, v) = w.admin.get("/api/v1/alarms?active=true").await;
            let list = v.as_array().unwrap().clone();
            if list.len() == want {
                return list;
            }

            assert!(std::time::Instant::now() < end, "not {want}: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };

    w.edit_image("shop/worker:missing").await;
    w.node.broken.store(true, Ordering::SeqCst);
    assert_eq!(w.deploy().await["state"], "failed");
    assert_eq!(w.view().await["instances"][0]["status"], "deployed");
    let alarm = firing(1).await.remove(0);
    assert_eq!((&alarm["resource"]["id"], &alarm["subject"]), (&json!(w.app), &json!("app.deploy.status")), "{alarm}");

    w.node.broken.store(false, Ordering::SeqCst);
    assert_eq!(w.deploy().await["state"], "succeeded");
    firing(0).await;
}
