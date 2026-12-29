//! A deploy in place counts as done only when the new copy runs (D-344),
//! and a document that checks a port its container does not publish says so
//! before it is deployed.

use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;
use crate::rollout_slots::{Node, listed};

async fn deploy(admin: &Client, app: &str) -> Value {
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");

    wait_job(admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await
}

#[tokio::test]
async fn a_copy_that_ends_at_once_fails_the_deploy() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let app = crate::app_deploy::container(&admin, "web", server).await;
    let node = Node::play(&h, server);

    *node.program.lock().unwrap() = json!({ "state": "ended", "exit_code": 3 });
    *node.state.lock().unwrap() = "exited";
    let failed = deploy(&admin, &app).await;
    assert_eq!(failed["status"], "failed", "{failed}");
    let why = failed["last_error"].as_str().unwrap();
    assert!(why.contains("ended with exit code 3") && why.contains("change back what you changed"), "{why}");

    // The node has this copy now, so it stays on record and under watch.
    let now = listed(&admin, &app, "on record", |_| true).await;
    let on_record = &now["instances"][0];
    assert_eq!((&on_record["status"], &on_record["state"]), (&json!("deployed"), &json!("exited")), "{now}");

    *node.program.lock().unwrap() = json!({ "state": "running", "run": "1" });
    *node.state.lock().unwrap() = "running";
    let done = deploy(&admin, &app).await;
    assert_eq!(done["status"], "succeeded", "{done}");
}

/// The node says once that the program restarts, while the deploy is still
/// watched. The answer to the deploy ("running") must not replace that.
#[tokio::test]
async fn what_the_node_reports_during_a_deploy_stays() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let app = crate::app_deploy::container(&admin, "web", server).await;
    let node = Node::play(&h, server);
    *node.program.lock().unwrap() = json!({ "state": "restarting", "exit_code": 3 });

    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    listed(&admin, &app, "the answer is on record", |a| a["instances"][0]["state"] == "running").await;

    let row = json!([{ "app": "web-prod/web", "name": "web", "slot": "", "release": "", "state": "restarting",
        "exit_code": 3, "container_id": "c1" }]);
    h.app.state.reconciler.observe_node(server, &row.to_string(), true).await;
    listed(&admin, &app, "the report is on record", |a| a["instances"][0]["state"] == "restarting").await;

    *node.program.lock().unwrap() = json!({ "state": "ended", "exit_code": 3 });
    let failed = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!(failed["status"], "failed", "{failed}");
    let now = listed(&admin, &app, "after the deploy", |_| true).await;
    assert_eq!(now["instances"][0]["state"], "restarting", "{now}");
}

#[tokio::test]
async fn a_document_with_a_check_on_another_port_is_noted() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    crate::app_deploy::container(&admin, "web", server).await;

    let doc = |port: u16| {
        json!({ "yaml": json!({
            "apiVersion": "forge/v1", "kind": "Deployment",
            "metadata": { "name": "web", "environment": "web-prod" },
            "spec": {
                "runtime": "container", "artifact": { "image": "nginx:1.28" }, "template": { "ports": ["8080:80"] },
                "strategy": { "type": "recreate" },
                "health": { "checks": { "readiness": [{ "name": "http", "probe": { "type": "http", "port": port } }] } },
            },
        }).to_string() })
    };

    for path in ["validate", "plan"] {
        let path = format!("/api/v1/deployments/{path}");
        let noted = |v: &Value| v["notes"].to_string().contains("is port 8080 on the node");

        let (s, v) = admin.post(&path, doc(80)).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(noted(&v), "{path}: {v}");
        let (_, v) = admin.post(&path, doc(8080)).await;
        assert!(!noted(&v), "{path}: {v}");
    }
}
