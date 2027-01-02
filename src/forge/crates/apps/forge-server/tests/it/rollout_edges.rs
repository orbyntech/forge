//! What a side-by-side rollout asks of the edges in front of the service:
//! that they split a path rule's traffic, and that they reach a new copy
//! before it gets any. The test plays the edge and the node.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_core::tags::FactsRepository;
use forge_core::{ServerId, Timestamp};
use forge_proto::messages::{CommandBody, CommandResult, command_body::Command};
use prost::Message;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// What the nodes were sent.
#[derive(Debug, Default)]
struct Sent {
    /// `(action, slot)` of each service command.
    apps: Vec<(String, String)>,
    /// The endpoint, each time it was applied.
    sites: Vec<Value>,
    /// The addresses of each TCP check.
    probes: Vec<Vec<String>>,
}

/// Plays agents until dropped: everything works, and new copies are
/// reachable from an edge while `reachable` says so.
struct Fleet {
    reachable: Arc<AtomicBool>,
    sent: Arc<Mutex<Sent>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Fleet {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

impl Fleet {
    fn play(h: &Harness, servers: &BTreeSet<ServerId>) -> Self {
        let reachable = Arc::new(AtomicBool::new(true));
        let sent = Arc::new(Mutex::new(Sent::default()));
        let mut tasks = Vec::new();

        for server in servers.iter().copied() {
            let hub = h.app.state.hub.clone();
            let (open, log) = (reachable.clone(), sent.clone());
            assert!(hub.take(server, 1).is_empty());

            tasks.push(tokio::spawn(async move {
                let wake = hub.notifier(server);

                loop {
                    for cmd in hub.take(server, 16) {
                        let body = CommandBody::decode(cmd.body.as_slice()).unwrap();
                        let answer = answer(body.command, open.load(Ordering::SeqCst), &mut log.lock().unwrap());
                        let mut result = CommandResult { operation_id: body.operation_id, ..Default::default() };

                        match answer {
                            Some(out) => (result.ok, result.output) = (true, out.to_string()),
                            None => result.error = "unexpected command".into(),
                        }

                        hub.resolve(server, result);
                    }

                    wake.notified().await;
                }
            }));
        }

        Self { reachable, sent, tasks }
    }

    fn sent<T>(&self, f: impl Fn(&Sent) -> T) -> T {
        f(&self.sent.lock().unwrap())
    }
}

fn answer(command: Option<Command>, reachable: bool, sent: &mut Sent) -> Option<Value> {
    match command? {
        Command::ContainerAction(c) if c.op == "info" => Some(json!({ "version": "27.0" })),
        Command::AppAction(a) => {
            let spec: Value = serde_json::from_str(&a.spec_json).unwrap();
            sent.apps.push((a.action.clone(), spec["slot"].as_str().unwrap_or_default().to_owned()));

            Some(match a.action.as_str() {
                "probe" => json!({ "ready": true, "checks": [] }),
                _ => json!({ "state": "running", "logs": null }),
            })
        }
        Command::SiteAction(s) => {
            sent.sites.push(serde_json::from_str(&s.spec_json).unwrap());
            Some(json!({ "state": "applied" }))
        }
        Command::NetProbe(p) => {
            assert!(p.tcp_only, "a ping says nothing about the port");
            let results: Vec<Value> =
                p.targets.iter().map(|t| json!({ "target": t, "method": "tcp", "reachable": reachable })).collect();
            sent.probes.push(p.targets);

            Some(json!({ "results": results }))
        }
        _ => None,
    }
}

/// A service on `lab-b` behind an applied endpoint on the edge `lab-a`.
struct Lab {
    h: Harness,
    admin: Client,
    app: String,
    fleet: Fleet,
}

/// `facts`: what the edge's agent reports. `same_node`: the edge is the node
/// the service runs on.
async fn lab(facts: Value, same_node: bool, routes: fn(&Value) -> Value) -> Lab {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let edge = crate::app_deploy::node(&h, "lab-a").await;
    let node = if same_node { edge } else { crate::app_deploy::node(&h, "lab-b").await };
    h.app.state.store.put_facts(edge, &facts, Timestamp(1)).await.unwrap();
    let app = crate::app_deploy::container(&admin, "web", node).await;
    let fleet = Fleet::play(&h, &BTreeSet::from([edge, node]));

    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let done = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
    assert_eq!(done["status"], "succeeded", "{done}");

    let mut site = routes(&json!([{ "kind": "app", "service_id": app, "port": 8080 }]));
    (site["name"], site["domains"], site["edges"]) = (json!("shop"), json!(["shop.example.com"]), json!([edge]));
    let (s, created) = admin.post("/api/v1/sites", site).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let (s, applied) = admin.post(&format!("/api/v1/sites/{}/apply", created["id"].as_str().unwrap()), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{applied}");
    *fleet.sent.lock().unwrap() = Sent::default();

    Lab { h, admin, app, fleet }
}

/// The service behind the endpoint's default rule.
fn at_root(targets: &Value) -> Value {
    json!({ "targets": targets })
}

/// The service behind the path rule `/api/` only.
fn at_api(targets: &Value) -> Value {
    json!({
        "targets": [{ "kind": "external", "address": "192.0.2.9:80" }],
        "rules": [{ "path": "/api/", "targets": targets }],
    })
}

impl Lab {
    /// Rolls out a new release with `strategy`; the deployment when it ended.
    async fn roll_out(&self, strategy: Value) -> Value {
        let doc = json!({
            "apiVersion": "forge/v1", "kind": "Deployment",
            "metadata": { "name": "web", "environment": "web-prod" },
            "spec": {
                "runtime": "container", "artifact": { "image": "nginx:1.28" }, "template": { "ports": ["8080:80"] },
                "strategy": strategy,
                "health": { "startupTimeout": "30s", "stabilizationPeriod": "0s" },
                "traffic": { "drainTimeout": "0s" },
            },
        });
        let (s, started) = self.admin.post("/api/v1/deployments", json!({ "yaml": doc.to_string() })).await;
        assert!(s.is_success(), "{started}");
        let path = format!("/api/v1/deployments/{}", started["deployment"]["id"].as_str().unwrap());
        let deadline = std::time::Instant::now() + Duration::from_secs(45);

        loop {
            let (_, d) = self.admin.get(&path).await;
            if !["pending", "running", "paused"].contains(&d["state"].as_str().unwrap()) {
                return d;
            }

            assert!(std::time::Instant::now() < deadline, "{d}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// `(slot, weight)` of each copy on record.
    async fn copies(&self) -> Vec<(String, i64)> {
        let id = self.app.parse().unwrap();
        let rows = forge_core::deploy::DeploymentRepository::list_slots(&self.h.app.state.store, id).await.unwrap();

        rows.into_iter().map(|s| (s.slot, i64::from(s.weight))).collect()
    }
}

/// The pause keeps the split: routes without one between them become one.
fn canary() -> Value {
    json!({ "type": "canary", "steps": [{ "weight": 10, "pause": "1s" }] })
}

fn blue_green() -> Value {
    json!({ "type": "blue-green" })
}

fn able() -> Value {
    json!({ "rule_weights": true, "tcp_probe": true })
}

fn warnings(d: &Value) -> Vec<&str> {
    let events = d["events"].as_array().unwrap();
    events.iter().filter(|e| e["level"] == "warn").map(|e| e["message"].as_str().unwrap()).collect()
}

/// The weights the endpoint's first path rule had, each time it was applied.
fn rule_weights(sent: &Sent) -> Vec<Vec<u64>> {
    let of = |site: &Value| {
        let weights = site["rules"][0]["weights"].as_object();
        let mut w: Vec<u64> = weights.into_iter().flatten().map(|(_, v)| v.as_u64().unwrap()).collect();
        w.sort_unstable();

        w
    };

    sent.sites.iter().map(of).collect()
}

#[tokio::test]
async fn a_canary_splits_the_traffic_of_a_path_rule() {
    let lab = lab(able(), false, at_api).await;
    let d = lab.roll_out(canary()).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert!(warnings(&d).is_empty(), "{d}");

    let applied = lab.fleet.sent(rule_weights);
    assert_eq!(applied.first(), Some(&vec![10, 90]), "{applied:?}");
    assert_eq!(applied.last(), Some(&vec![]), "one copy: no weights, {applied:?}");

    // The new copy was checked once, before its first traffic.
    let probes = lab.fleet.sent(|s| s.probes.clone());
    assert_eq!(probes.len(), 1, "{probes:?}");
    assert!(probes[0][0].starts_with("lab-b:2"), "{probes:?}");
}

/// An edge that would refuse the endpoint halfway through: nothing starts.
#[tokio::test]
async fn a_canary_behind_a_path_rule_is_refused_on_an_old_edge() {
    let lab = lab(json!({ "tcp_probe": true }), false, at_api).await;
    let d = lab.roll_out(canary()).await;
    assert_eq!(d["state"], "failed", "{d}");
    let error = d["error"].as_str().unwrap();
    assert!(error.contains("lab-a") && error.contains("/api/") && error.contains("update the agent"), "{error}");
    assert!(lab.fleet.sent(|s| s.apps.is_empty() && s.sites.is_empty()), "{:?}", lab.fleet.sent.lock().unwrap());
    assert!(lab.copies().await.is_empty());

    // All the traffic at once needs no weights.
    let d = lab.roll_out(blue_green()).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    assert!(lab.fleet.sent(rule_weights).iter().all(Vec::is_empty));
    assert_eq!(lab.copies().await, [("a".to_owned(), 100)]);
}

/// The default rule has always had weights: an old edge is no obstacle.
#[tokio::test]
async fn an_old_edge_is_warned_about_and_still_served() {
    let lab = lab(json!({}), false, at_root).await;
    let d = lab.roll_out(canary()).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    let warned = warnings(&d);
    assert!(warned.len() == 1 && warned[0].contains("lab-a") && warned[0].contains("too old"), "{warned:?}");
    assert!(lab.fleet.sent(|s| s.probes.is_empty()));
}

#[tokio::test]
async fn a_copy_an_edge_cannot_reach_gets_no_traffic() {
    let lab = lab(able(), false, at_root).await;
    lab.fleet.reachable.store(false, Ordering::SeqCst);
    let d = lab.roll_out(blue_green()).await;
    assert_eq!(d["state"], "failed", "{d}");
    let error = d["error"].as_str().unwrap();

    for part in ["edge lab-a", "node lab-b", "lab-b:2", "TCP 20000-29999 must be open from the edge to the node"] {
        assert!(error.contains(part), "{part}: {error}");
    }

    // The old copy keeps all the traffic; the new one is gone.
    assert_eq!(lab.copies().await, [(String::new(), 100)]);
    assert!(lab.fleet.sent(|s| s.sites.is_empty()), "the endpoint was not touched");
    let apps = lab.fleet.sent(|s| s.apps.clone());
    assert_eq!(apps.last(), Some(&("retire".to_owned(), "a".to_owned())), "{apps:?}");

    // With the ports open, the same rollout goes through.
    lab.fleet.reachable.store(true, Ordering::SeqCst);
    let d = lab.roll_out(blue_green()).await;
    assert_eq!(d["state"], "succeeded", "{d}");
}

#[tokio::test]
async fn an_edge_that_is_the_node_only_warns() {
    let lab = lab(able(), true, at_root).await;
    lab.fleet.reachable.store(false, Ordering::SeqCst);
    let d = lab.roll_out(blue_green()).await;
    assert_eq!(d["state"], "succeeded", "{d}");
    let warned = warnings(&d);
    assert!(warned.len() == 1 && warned[0].contains("on the same node"), "{warned:?}");
}

/// A copy that is removed leaves the endpoint at once, not at its next deploy.
#[tokio::test]
async fn a_removed_copy_leaves_the_endpoint() {
    let lab = lab(able(), false, at_root).await;
    let (_, one) = lab.admin.get(&format!("/api/v1/services/{}", lab.app)).await;
    let node = one["instances"][0]["server_id"].clone();
    let (_, servers) = lab.admin.get("/api/v1/servers").await;
    let edge = servers.as_array().unwrap().iter().find(|s| s["hostname"] == "lab-a").unwrap()["id"].clone();
    let both = json!([{ "server_id": node }, { "server_id": edge }]);
    let (s, r) = lab.admin.put(&format!("/api/v1/services/{}/instances", lab.app), both).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    // Only placed there: nothing runs, so the node gets no local name.
    let (_, names) = lab.admin.get("/api/v1/names").await;
    let of_app: Vec<_> = names["names"].as_array().unwrap().iter().filter(|n| n["kind"] == "service").collect();
    assert!(of_app.iter().all(|n| n["server_id"] == node), "{names}");

    let action = format!("/api/v1/services/{}/instances/{}/actions", lab.app, edge.as_str().unwrap());
    let (s, done) = lab.admin.post(&action, json!({ "action": "remove" })).await;
    assert_eq!((s, &done["status"]), (StatusCode::OK, &json!("succeeded")), "{done}");

    let applied = lab.fleet.sent(|s| s.sites.clone());
    assert_eq!(applied.len(), 1, "{applied:?}");
    assert_eq!(applied[0]["upstreams"].as_array().map(Vec::len), Some(1), "{applied:?}");
}

/// D-330: with the switch on, a copy whose checks fail leaves the endpoint
/// while the other one is healthy, and comes back.
#[tokio::test]
async fn an_unhealthy_copy_leaves_the_endpoint_and_comes_back() {
    let lab = lab(able(), false, at_root).await;
    let (_, one) = lab.admin.get(&format!("/api/v1/services/{}", lab.app)).await;
    let node: ServerId = one["instances"][0]["server_id"].as_str().unwrap().parse().unwrap();
    let (_, servers) = lab.admin.get("/api/v1/servers").await;
    let edge: ServerId = servers.as_array().unwrap().iter().find(|s| s["hostname"] == "lab-a").unwrap()["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let both = json!([{ "server_id": node }, { "server_id": edge }]);
    let (s, r) = lab.admin.put(&format!("/api/v1/services/{}/instances", lab.app), both).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    let environment = one["spec"]["environment"].as_str().unwrap().to_owned();
    let report = |server: ServerId, state: &'static str| {
        let one = |purpose: &str| forge_proto::messages::HealthReport {
            environment: environment.clone(),
            app: "web".into(),
            purpose: purpose.into(),
            check: "default".into(),
            state: state.into(),
            reason: String::new(),
            detail: String::new(),
            generation: "g".into(),
            observed_at_ms: lab.h.app.state.clock.now().0,
            fresh_for_ms: 90_000,
            policy_revision: 0,
        };
        lab.h.app.state.health_area.ingest.ingest(server, vec![one("liveness"), one("readiness")]);
    };
    let unhealthy = lab.h.app.state.workloads.unhealthy.clone();
    let path = format!("/api/v1/services/{}", lab.app);
    let out = async |want: usize| {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);

        loop {
            // The gap between two changes is not what this test is about.
            unhealthy.changed.lock().unwrap().clear();
            unhealthy.tick().await.unwrap();
            let (_, now) = lab.admin.get(&path).await;

            if now["traffic"]["taken_out"].as_array().map(Vec::len) == Some(want) {
                return now;
            }

            assert!(std::time::Instant::now() < deadline, "{now}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let upstreams =
        || lab.fleet.sent(|s| s.sites.last().map(|x| x["upstreams"].as_array().map_or(0, Vec::len))).unwrap_or(0);

    report(edge, "passing");
    report(node, "failing");

    // Off: nothing happens.
    unhealthy.tick().await.unwrap();
    assert!(lab.fleet.sent(|s| s.sites.is_empty()));

    let (s, view) = lab.admin.put(&format!("{path}/traffic"), json!({ "take_out_unhealthy": true })).await;
    assert_eq!((s, &view["take_out_unhealthy"]), (StatusCode::OK, &json!(true)), "{view}");
    let now = out(1).await;
    assert_eq!(now["traffic"]["taken_out"][0]["server_id"], json!(node), "{now}");
    assert_eq!(upstreams(), 1);

    // Both fail: every copy gets requests again.
    report(edge, "failing");
    out(0).await;
    assert_eq!(upstreams(), 2);

    let (_, audit) = lab.admin.get("/api/v1/audit?action=service.traffic.copies").await;
    assert!(audit.to_string().contains("system:ingress"), "{audit}");
}
