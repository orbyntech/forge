//! D-324, the feed behind the Live events panel: one line per job in words,
//! routine checks left out, history, what no job tells, and nobody receives
//! an event about something they may not view.

use std::time::Duration;

use forge_activity::NodeChange;
use forge_core::model::{AgentStatus, NewJob};
use forge_core::{AuthzContext, EntityRef, Principal, ServerId};
use futures::StreamExt;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::app_deploy::{container, fake_node, node};
use crate::common::*;

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn recent(c: &Client, query: &str) -> Vec<Value> {
    let (s, v) = c.get(&format!("/api/v1/events/recent{query}")).await;
    assert_eq!(s, StatusCode::OK, "{v}");

    v["events"].as_array().unwrap().clone()
}

/// Reads the history until an event matches `found`.
async fn wait_for(c: &Client, what: &str, found: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);

    loop {
        let events = recent(c, "").await;

        if let Some(e) = events.iter().find(|e| found(e)) {
            return e.clone();
        }

        assert!(tokio::time::Instant::now() < deadline, "no event for {what}: {events:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn socket(h: &Harness, c: &Client) -> Socket {
    let (s, key) = c.post("/api/v1/api-keys", json!({ "name": "events", "expires_days": 1 })).await;
    assert_eq!(s, StatusCode::CREATED, "{key}");
    let url = format!("{}/api/v1/events", h.base.replacen("http", "ws", 1));
    let mut req = url.into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {}", key["secret"].as_str().unwrap()).parse().unwrap());

    tokio_tungstenite::connect_async(req).await.unwrap().0
}

async fn next(ws: &mut Socket) -> Value {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(20), ws.next()).await.expect("an event").unwrap().unwrap();

        if let Message::Text(t) = m {
            return serde_json::from_str(t.as_str()).unwrap();
        }
    }
}

/// Runs a read-only command on `server` as the engine does for a routine check.
async fn check(h: &Harness, admin: &Client, server: ServerId, command: Value) -> Value {
    let me = admin.get("/api/v1/me").await.1["user"]["id"].as_str().unwrap().parse().unwrap();
    let job = NewJob {
        kind: "agent.command".into(),
        workspace_id: Some(h.default_org.parse().unwrap()),
        resource: EntityRef::server(server),
        principal: Principal::User(me),
        context: AuthzContext { mfa: true },
        idempotency_key: None,
        payload: json!({ "server_id": server, "command": command, "ttl_ms": 1000 }),
        max_attempts: 1,
    };
    let id = h.app.state.jobs.submit(job).await.unwrap().id.to_string();

    wait_job(admin, &id, Duration::from_secs(60)).await
}

#[tokio::test]
async fn a_deploy_is_one_line_with_names_a_result_and_a_duration() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-b").await;
    let app = container(&admin, "shop", server).await;
    let _fake = fake_node(&h, server, true);
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
    let job = jobs[0]["id"].as_str().unwrap().to_owned();
    wait_job(&admin, &job, Duration::from_secs(60)).await;

    let id = format!("job:{job}");
    let e = wait_for(&admin, "the deploy", |e| e["id"] == id.as_str() && e["status"] == "succeeded").await;
    assert_eq!(
        (e["type"].as_str(), e["category"].as_str(), e["severity"].as_str()),
        (Some("job"), Some("deploy"), Some("ok"))
    );
    assert_eq!(e["title"], "Deploy shop", "{e}");
    assert_eq!(e["service"]["id"], app.as_str());
    assert_eq!(e["node"]["name"], "lab-b", "{e}");
    assert!(e["environment"]["name"].is_string() && e["actor"].is_string(), "{e}");
    assert!(e["finished_at"].as_i64() >= e["started_at"].as_i64() && e["started_at"].is_i64(), "{e}");
    assert!(e.get("payload").is_none() && e.get("visible_to").is_none(), "{e}");

    let lines = recent(&admin, "").await.iter().filter(|e| e["id"] == id.as_str()).count();
    assert_eq!(lines, 1);

    // The service's creation is a line too, from the audit log.
    wait_for(&admin, "the new service", |e| e["title"] == "Service shop was created").await;
}

#[tokio::test]
async fn routine_checks_are_left_out_until_asked_for_unless_they_fail() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-b").await;

    let _fake = fake_node(&h, server, true);

    // The node refuses this one: a failure is always shown.
    let done = check(&h, &admin, server, json!({ "type": "ping" })).await;
    assert_eq!(done["status"], "failed", "{done}");
    let id = format!("job:{}", done["id"].as_str().unwrap());
    let e = wait_for(&admin, "the failed check", |e| e["id"] == id.as_str()).await;
    assert_eq!((e["severity"].as_str(), e["background"].as_bool()), (Some("failure"), Some(false)), "{e}");
    assert!(e["error"].as_str().is_some_and(|m| !m.is_empty() && !m.starts_with("step `")), "{e}");
    assert!(e["step_label"].is_string(), "{e}");

    // One that works is there only for those who ask.
    let done = check(&h, &admin, server, json!({ "type": "container", "op": "info" })).await;
    assert_eq!(done["status"], "succeeded", "{done}");
    let id = format!("job:{}", done["id"].as_str().unwrap());
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);

    while !recent(&admin, "?background=true").await.iter().any(|e| e["id"] == id.as_str()) {
        assert!(tokio::time::Instant::now() < deadline, "the check never reached the history");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert!(!recent(&admin, "").await.iter().any(|e| e["id"] == id.as_str()));
}

#[tokio::test]
async fn a_user_of_one_environment_never_receives_events_of_another() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-b").await;
    let _fake = fake_node(&h, server, true);
    let shop = container(&admin, "shop", server).await;
    let bank = container(&admin, "bank", server).await;
    let (_, svc) = admin.get(&format!("/api/v1/services/{shop}")).await;
    let scope = format!("environment:{}", svc["environment_id"].as_str().unwrap());
    let limited = user_with_role(&h, &admin, "dev@example.com", "developer", &scope).await;
    let mut ws = socket(&h, &limited).await;

    // The other environment first, so that everything about it was sent
    // before the last event about theirs arrives.
    let exit = |app: &str| forge_activity::ContainerExit {
        name: format!("forge-app-{}", app.replace('/', "-")),
        app: app.into(),
        stack: String::new(),
        exit_code: 137,
        out_of_memory: true,
        restarted: true,
        at: h.app.state.clock.now(),
    };
    let now = h.app.state.clock.now();
    h.app.state.activity.node_changed(NodeChange::new(server, AgentStatus::Offline));
    h.app.state.activity.container_exits(server, vec![exit("bank-prod/bank")], now).await;

    for app in [&bank, &shop] {
        let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
        assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");

        for j in jobs.as_array().unwrap() {
            wait_job(&admin, j["id"].as_str().unwrap(), Duration::from_secs(60)).await;
        }
    }

    h.app.state.activity.container_exits(server, vec![exit("shop-prod/shop")], h.app.state.clock.now()).await;

    // Live: everything up to their container's exit is about theirs.
    loop {
        let e = next(&mut ws).await;
        assert_eq!(e["environment"]["name"], "shop-prod", "{e}");

        if e["category"] == "container" {
            assert_eq!(e["title"], "shop exited and was restarted", "{e}");
            assert_eq!(e["detail"], "exit code 137, out of memory", "{e}");

            break;
        }
    }

    // History: the same rule, and the administrator sees both.
    wait_for(&admin, "the other exit", |e| e["title"] == "bank exited and was restarted").await;
    wait_for(&limited, "their deploy", |e| e["title"] == "Deploy shop").await;
    let mine = recent(&limited, "?background=true").await;
    assert!(mine.iter().all(|e| e["environment"]["name"] == "shop-prod"), "{mine:#?}");
}

#[tokio::test]
async fn exits_are_counted_on_one_line_and_a_node_that_leaves_is_named() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-b").await;
    let feed = &h.app.state.activity;

    // Within one hour, whatever the time is now.
    let hour = h.app.state.clock.now().0 / 3_600_000 * 3_600_000;

    for ms in [1, 2, 2, 3] {
        let e = forge_activity::ContainerExit {
            name: "worker".into(),
            app: String::new(),
            stack: String::new(),
            exit_code: 1,
            out_of_memory: false,
            restarted: false,
            at: forge_core::Timestamp(hour - 3_600_000 + ms),
        };
        feed.container_exits(server, vec![e], h.app.state.clock.now()).await;
    }

    let lines: Vec<Value> = recent(&admin, "").await.into_iter().filter(|e| e["category"] == "container").collect();
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert_eq!(lines[0]["title"], "Container worker exited");
    assert_eq!(lines[0]["detail"], "exit code 1, 3 times within an hour", "the repeated report counts once");

    feed.node_changed(NodeChange::new(server, AgentStatus::Offline));
    let e = wait_for(&admin, "the node", |e| e["title"] == "lab-b is offline").await;
    assert_eq!((e["type"].as_str(), e["status"].as_str()), (Some("server"), Some("offline")), "{e}");
    assert_eq!(e["server_id"], server.to_string());
}

/// A job kind without words would show as its technical name.
#[tokio::test]
async fn every_job_kind_has_words() {
    let h = start().await;
    let missing: Vec<_> = h.app.state.jobs.registry().kinds().filter(|k| !forge_activity::describes(k)).collect();

    assert!(missing.is_empty(), "add these job kinds to forge-activity: {missing:?}");
}

/// A page opened while a job runs must not show an earlier step.
#[tokio::test]
async fn the_history_of_a_running_job_has_its_current_step() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-b").await;
    let app = container(&admin, "shop", server).await;

    // Connected, but it never answers.
    assert!(h.app.state.hub.take(server, 1).is_empty());
    let (s, jobs) = admin.post(&format!("/api/v1/services/{app}/deploy"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");

    let e = wait_for(&admin, "the second step", |e| e["step"] == "await_result").await;
    assert_eq!((e["status"].as_str(), e["step_label"].as_str()), (Some("running"), Some("Waiting for the node")));
}
