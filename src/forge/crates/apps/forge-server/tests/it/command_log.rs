//! The command log (D-325): a terminal opened through Forge is recorded, its
//! commands count only from its own node, and only auditors and the person
//! read them.

use std::time::Duration;

use forge_command_log::Reported;
use forge_core::{ServerId, Timestamp};
use futures::SinkExt;
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use crate::common::*;
use crate::container_shell::{FakeHelper, api_key, node, shell, status};

fn command(session: &str, seq: u64, text: &str) -> Reported {
    Reported {
        run: "r1".into(),
        seq,
        session: session.into(),
        // A node whose clock is far ahead.
        at: Timestamp(i64::MAX),
        command: text.into(),
        directory: "/".into(),
        account: "0".into(),
        typed: true,
        truncated: false,
        skipped: 0,
    }
}

/// Asks until `ok` accepts the answer.
pub(crate) async fn until(c: &Client, path: &str, ok: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..200 {
        let (s, v) = c.get(path).await;
        assert_eq!(s, StatusCode::OK, "{v}");

        if ok(&v) {
            return v;
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    panic!("{path} never got there");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_terminal_and_its_commands_are_recorded_and_watched() {
    let h = start_with(|c| {
        c.security.require_mfa = false;
        c.alerts.evaluate_interval_ms = 100;
    })
    .await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let token = api_key(&admin).await;
    let (node, _agent) = node(&h, &admin, FakeHelper::default()).await;
    let id: ServerId = node.parse().unwrap();
    let on = |field: &str, pattern: &str| json!({"field": field, "op": "matches", "pattern": pattern});
    let rule = |subject: &str, conditions: Value| {
        json!({"name": subject, "severity": "major", "scope": {"kind": "servers"}, "subject": subject,
               "spec": {"conditions": conditions}})
    };
    let (s, b) = admin.post("/api/v1/alert-rules", rule("terminal.open", json!([on("container", "^web")]))).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = admin.post("/api/v1/alert-rules", rule("terminal.command", json!([on("command", "^rm ")]))).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");
    let (s, b) = admin.post("/api/v1/alert-rules", rule("terminal.command", json!([on("command", "(")]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{b}");

    // Opened by id; the record has the name the node gives.
    let mut ws = shell(&h.base, &node, "abc123", &token).await;
    let ready = status(&mut ws, &mut Vec::new()).await;
    assert_eq!(ready["recorded"], true, "{ready}");
    let session = ready["session"].as_str().unwrap().to_owned();
    let v = until(&admin, "/api/v1/command-log/sessions", |v| v["items"][0]["container"] == "web-1").await;
    assert_eq!((&v["items"][0]["id"], &v["items"][0]["kind"]), (&json!(session), &json!("container")));
    assert!(v["items"][0].get("ended_at").is_none());
    until(&admin, "/api/v1/alarms?active=true", |v| v.to_string().contains("terminal.open")).await;

    // Sent twice, stored once; another node cannot add to this terminal.
    let log = &h.app.state.remote.command_log;
    log.received(id, vec![command(&session, 1, "ls"), command(&session, 2, "rm -r x")]).await;
    log.received(id, vec![command(&session, 2, "rm -r x")]).await;
    log.received(ServerId::new(), vec![command(&session, 3, "forged")]).await;
    let (_, v) = admin.get("/api/v1/command-log/commands").await;
    let texts: Vec<&str> = v["items"].as_array().unwrap().iter().map(|c| c["command"].as_str().unwrap()).collect();
    assert_eq!(texts, ["rm -r x", "ls"]);
    assert!(v["items"][0]["at"].as_i64().unwrap() < i64::MAX, "never in the future");
    until(&admin, "/api/v1/alarms?active=true", |v| v.to_string().contains("terminal.command")).await;

    let (s, p) =
        admin.post("/api/v1/command-log/preview", json!({"spec": {"conditions": [on("command", "^rm")]}})).await;
    assert_eq!((s, &p["compared"], &p["matched"]), (StatusCode::OK, &json!(2), &json!(1)), "{p}");

    // Somebody without `remote.history` reads only their own terminals.
    let scope = format!("workspace:{}", h.default_org);
    let ops = user_with_role(&h, &admin, "ops@example.com", "operator", &scope).await;
    assert_eq!(ops.get("/api/v1/command-log/commands").await.0, StatusCode::FORBIDDEN);
    assert_eq!(ops.get(&format!("/api/v1/command-log/commands?session={session}")).await.0, StatusCode::FORBIDDEN);
    let (s, v) = ops.get(&format!("/api/v1/command-log/commands?mine=true&session={session}")).await;
    assert_eq!((s, v["items"].as_array().unwrap().len()), (StatusCode::OK, 0));

    ws.send(Message::Binary(b"exit 3\n".to_vec().into())).await.unwrap();
    until(&admin, "/api/v1/command-log/sessions", |v| v["items"][0]["ended_at"].is_i64()).await;
    until(&admin, "/api/v1/alarms?active=true", |v| !v.to_string().contains("terminal.open")).await;
}
