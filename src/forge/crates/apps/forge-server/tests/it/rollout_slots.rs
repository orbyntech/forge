//! A blue-green rollout on a node, played by the test (D-308): the old copy
//! stays on record while the new one starts, a new copy that cannot start
//! leaves the service deployed, and the release that serves is the one a
//! node's reports are compared with.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_proto::messages::{CommandBody, CommandResult, command_body::Command};
use prost::Message;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// Answers a node's commands and keeps the `(action, slot)` it was sent.
pub(crate) struct Node {
    /// Probes say ready.
    pub(crate) ready: Arc<AtomicBool>,
    /// Deploys fail, as for an image that cannot be pulled.
    pub(crate) broken: Arc<AtomicBool>,
    /// Every action but a probe and a deploy fails.
    pub(crate) stuck: Arc<AtomicBool>,
    /// What `status` answers; `running` at first.
    pub(crate) state: Arc<Mutex<&'static str>>,
    /// What its program does, as an agent from 0.1.10 says; null at first.
    pub(crate) program: Arc<Mutex<Value>>,
    pub(crate) seen: Arc<Mutex<Vec<(String, String)>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Node {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Node {
    pub(crate) fn play(h: &Harness, server: forge_core::ServerId) -> Self {
        let hub = h.app.state.hub.clone();
        let (ready, broken) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let state = Arc::new(Mutex::new("running"));
        let program = Arc::new(Mutex::new(Value::Null));
        let (is_ready, is_broken, log, now) = (ready.clone(), broken.clone(), seen.clone(), state.clone());
        let does = program.clone();
        let stuck = Arc::new(AtomicBool::new(false));
        let is_stuck = stuck.clone();

        assert!(hub.take(server, 1).is_empty());
        let task = tokio::spawn(async move {
            let wake = hub.notifier(server);

            loop {
                for cmd in hub.take(server, 16) {
                    let body = CommandBody::decode(cmd.body.as_slice()).unwrap();

                    let answer: Result<Value, String> = match body.command {
                        Some(Command::ContainerAction(c)) if c.op == "info" => Ok(json!({ "version": "27.0" })),
                        Some(Command::AppAction(a)) => {
                            let spec: Value = serde_json::from_str(&a.spec_json).unwrap();
                            let slot = spec["slot"].as_str().unwrap_or_default().to_owned();
                            log.lock().unwrap().push((a.action.clone(), slot));

                            let program = does.lock().unwrap().clone();

                            match a.action.as_str() {
                                "probe" => Ok(
                                    json!({ "ready": is_ready.load(Ordering::SeqCst), "checks": [], "program": program }),
                                ),
                                "deploy" if is_broken.load(Ordering::SeqCst) => Err("cannot pull the image".into()),
                                action if action != "deploy" && is_stuck.load(Ordering::SeqCst) => {
                                    Err("cannot stop https://bot:s3cret@registry.example/x".into())
                                }
                                _ => Ok(json!({ "state": *now.lock().unwrap(), "logs": null, "program": program })),
                            }
                        }
                        _ => Err("unexpected command".into()),
                    };

                    let mut result = CommandResult { operation_id: body.operation_id, ..Default::default() };

                    match answer {
                        Ok(out) => (result.ok, result.output) = (true, out.to_string()),
                        Err(e) => result.error = e,
                    }

                    hub.resolve(server, result);
                }

                wake.notified().await;
            }
        });

        Self { ready, broken, stuck, state, program, seen, task }
    }
}

pub(crate) fn blue_green(image: &str) -> Value {
    document(blue_green_spec(image))
}

fn blue_green_spec(image: &str) -> Value {
    json!({
        "runtime": "container", "artifact": { "image": image }, "template": { "ports": ["8080:80"] },
        "strategy": { "type": "blue-green" },
        "health": { "startupTimeout": "30s", "stabilizationPeriod": "0s" },
        "traffic": { "drainTimeout": "0s" },
    })
}

fn document(spec: Value) -> Value {
    json!({ "yaml": json!({
        "apiVersion": "forge/v1", "kind": "Deployment",
        "metadata": { "name": "web", "environment": "web-prod" }, "spec": spec,
    }).to_string() })
}

/// The service as the list shows it, once `done` says so.
pub(crate) async fn listed(c: &Client, id: &str, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);

    loop {
        let (_, list) = c.get("/api/v1/services").await;
        let app = list.as_array().unwrap().iter().find(|a| a["id"] == json!(id)).unwrap().clone();
        if done(&app) {
            return app;
        }

        assert!(std::time::Instant::now() < deadline, "{what}: {app}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `(slot, release, weight, state)` of each copy.
pub(crate) fn copies(app: &Value) -> Vec<(&str, i64, i64, &str)> {
    app["slots"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let text = |k: &str| s[k].as_str().unwrap();
            (text("slot"), s["release_number"].as_i64().unwrap(), s["weight"].as_i64().unwrap(), text("state"))
        })
        .collect()
}

pub(crate) async fn finished(c: &Client, started: &Value) -> Value {
    let id = started["deployment"]["id"].as_str().unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(45);

    loop {
        let (_, d) = c.get(&format!("/api/v1/deployments/{id}")).await;
        if !["pending", "running", "paused"].contains(&d["state"].as_str().unwrap()) {
            return d;
        }

        assert!(std::time::Instant::now() < deadline, "{d}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn blue_green_keeps_the_serving_copy_on_record_until_traffic_moves() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let app = crate::app_deploy::container(&admin, "web", server).await;
    let node = Node::play(&h, server);

    // It runs in place first, as any service does before its first rollout.
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let done = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!(done["status"], "succeeded", "{done}");
    let before = listed(&admin, &app, "deployed", |a| a["instances"][0]["status"] == "deployed").await;
    assert!(copies(&before).is_empty(), "{before}");

    // Without an endpoint nothing could reach the second copy: refused.
    let (s, e) = admin.post("/api/v1/deployments", blue_green("nginx:1.28")).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{e}");
    let site = json!({
        "name": "web", "domains": ["web.example.com"], "edges": [server],
        "targets": [{ "kind": "app", "service_id": app, "port": 8080 }],
    });
    let (s, created) = admin.post("/api/v1/sites", site.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");

    // While the new copy is not ready, both are listed and the old one has
    // all the traffic, also for an endpoint resolved right now.
    let (s, started) = admin.post("/api/v1/deployments", blue_green("nginx:1.28")).await;
    assert!(s.is_success(), "{started}");
    let during = listed(&admin, &app, "both copies", |a| copies(a).iter().any(|c| c.3 == "started")).await;
    assert_eq!(copies(&during), [("", 0, 100, "ready"), ("a", 1, 0, "started")], "{during}");
    let (_, preview) = admin.post("/api/v1/sites/preview", site).await;
    assert_eq!(preview["upstreams"].as_array().map(Vec::len), Some(1), "the old copy: {preview}");

    let shell = |a: &Value| a["shell_targets"][0]["container"].clone();
    let (_, one) = admin.get(&format!("/api/v1/services/{app}")).await;
    assert_eq!(shell(&one), "forge-app-web-prod-web", "a shell opens in the copy that serves");

    // Nobody replaces or removes the serving copy underneath the rollout.
    let (s, e) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let action = format!("/api/v1/services/{app}/instances/{server}/actions");

    for refused in ["deploy", "remove"] {
        let (s, e) = admin.post(&action, json!({ "action": refused })).await;
        assert_eq!(s, StatusCode::CONFLICT, "{refused}: {e}");
    }

    // Ready: traffic moves, the old copy goes, and the release is recorded.
    node.ready.store(true, Ordering::SeqCst);
    let d = finished(&admin, &started).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    let after = listed(&admin, &app, "one copy", |a| copies(a).len() == 1).await;
    assert_eq!(copies(&after), [("a", 1, 100, "ready")]);
    assert_eq!(after["instances"][0]["deployed_release"], "1", "{after}");
    assert_eq!(after["instances"][0]["last_job_id"], started["deployment"]["job_id"], "the reconciler acts as them");
    let (_, one) = admin.get(&format!("/api/v1/services/{app}")).await;
    assert_eq!(shell(&one), "forge-app-web-prod-web--a");
    let sent = node.seen.lock().unwrap().clone();
    let at = |action: &str, slot: &str| sent.iter().position(|(a, s)| a == action && s == slot);
    assert!(at("deploy", "a") < at("retire", ""), "the old copy stops last: {sent:?}");

    // A new copy that cannot start: the service stays deployed on release 1.
    node.broken.store(true, Ordering::SeqCst);
    let (s, started) = admin.post("/api/v1/deployments", blue_green("nginx:broken")).await;
    assert!(s.is_success(), "{started}");
    let d = finished(&admin, &started).await;
    assert_eq!(d["state"], "failed", "{d}");
    assert!(d["error"].as_str().unwrap().contains("cannot pull"), "{d}");
    let after = listed(&admin, &app, "the failed copy is gone", |a| copies(a).len() == 1).await;
    assert_eq!(copies(&after), [("a", 1, 100, "ready")]);
    let i = &after["instances"][0];
    assert_eq!(
        (&i["status"], &i["deployed_release"], &i["last_error"]),
        (&json!("deployed"), &json!("1"), &Value::Null),
        "{i}"
    );
}

/// A release that leaves a node out takes it out of the endpoints before the
/// service is removed there, whether or not that node answers.
#[tokio::test]
async fn a_node_a_release_leaves_gets_no_traffic_before_it_is_removed() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let stays = crate::app_deploy::node(&h, "lab-a").await;
    let leaves = crate::app_deploy::node(&h, "lab-b").await;
    let app = crate::app_deploy::container(&admin, "web", stays).await;
    let both = json!([{ "server_id": stays }, { "server_id": leaves }]);
    let (s, r) = admin.put(&format!("/api/v1/services/{app}/instances"), both).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let site = json!({
        "name": "web", "domains": ["web.example.com"], "edges": [stays],
        "targets": [{ "kind": "app", "service_id": app, "port": 8080 }],
    });
    let (s, created) = admin.post("/api/v1/sites", site.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");

    // Only the node that stays has an agent: the removal on the other waits.
    let node = Node::play(&h, stays);
    node.ready.store(true, Ordering::SeqCst);
    let mut spec = blue_green_spec("nginx:1.28");
    spec["placement"] = json!({ "nodes": ["lab-a"] });
    let (s, started) = admin.post("/api/v1/deployments", document(spec)).await;
    assert!(s.is_success(), "{started}");
    let d = finished(&admin, &started).await;
    assert_eq!(d["state"], "succeeded", "{d}");

    let after = listed(&admin, &app, "the node still has it", |a| a["instances"].as_array().unwrap().len() == 2).await;
    let left: Vec<_> = after["slots"].as_array().unwrap().iter().filter(|s| s["server_id"] == json!(leaves)).collect();
    assert_eq!((left.len(), &left[0]["weight"]), (1, &json!(0)), "{after}");
    let (_, preview) = admin.post("/api/v1/sites/preview", site).await;
    assert_eq!(preview["upstreams"].as_array().map(Vec::len), Some(1), "only the node that stays: {preview}");
}
