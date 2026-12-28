//! `forge nodes exec` against a node that answers: what the history keeps.

use forge_core::access_windows::{AccessWindow, Day};
use forge_core::permissions::{AccessPolicy, PermissionRepository, ProfileAssignment};
use forge_core::{EntityRef, ProfileAssignmentId, ServerId, Timestamp, UserId};
use futures::{SinkExt, StreamExt};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::fake_sshd;
use super::login_grants::{admin, node, operator, start};
use crate::common::*;

/// A person whose only access to `node` ends in three seconds, with an API
/// key. A window that would also give it closed within the past minute.
pub(crate) async fn short_access(h: &Harness, admin: &Client, node: ServerId, finish_minutes: u32) -> (Client, String) {
    let ops = operator(h, admin, "ops@example.com").await;
    let token = super::container_shell::api_key(&ops).await;
    let user: UserId = h.app.state.remote.directory.find_user("ops@example.com").await.unwrap();
    let (_, bindings) = admin.get("/api/v1/role-bindings").await;
    let binding = bindings.as_array().unwrap().iter().find(|b| b["user_id"] == user.to_string()).unwrap();
    let path = format!("/api/v1/role-bindings/{}", binding["id"].as_str().unwrap());
    assert!(admin.call(reqwest::Method::DELETE, &path, None).await.0.is_success());

    let profile = h.app.state.store.list_profiles().await.unwrap().into_iter().find(|p| p.name == "Operator").unwrap();
    let now = h.app.state.remote.clock.now();
    let minute = |at: i64| {
        let m = at.div_euclid(60_000).rem_euclid(1_440);

        format!("{:02}:{:02}", m / 60, m % 60).parse().unwrap()
    };
    let window = AccessWindow {
        name: "Night maintenance".into(),
        days: Day::ALL.to_vec(),
        start: minute(now.0 - 2 * 3_600_000),
        end: minute(now.0),
        zone: "UTC".into(),
        first_day: None,
        last_day: None,
        finish_minutes,
        reason_required: false,
        skip_approval: false,
    };
    let short = ProfileAssignment {
        id: ProfileAssignmentId::new(),
        user_id: Some(user),
        group_id: None,
        profile_id: profile.id,
        scope: EntityRef::server(node),
        expires_at: Some(Timestamp(now.0 + 3_000)),
        window: None,
        created_by: "test".into(),
        created_at: now,
    };
    let closed =
        ProfileAssignment { id: ProfileAssignmentId::new(), expires_at: None, window: Some(window), ..short.clone() };
    let policy = &h.app.state.policy;

    for a in [&short, &closed] {
        AccessPolicy::link_assignment(&**policy, a, profile.revision).unwrap();
    }

    (ops, token)
}

const SESSIONS: &str = "/api/v1/command-log/sessions";

/// What `forge nodes exec` got back.
#[derive(Debug, Default)]
pub(crate) struct Ran {
    pub(crate) frames: Vec<Value>,
    pub(crate) output: String,
}

impl Ran {
    pub(crate) fn reason(&self) -> &str {
        self.frames.last().and_then(|f| f["reason"].as_str()).unwrap_or("")
    }

    pub(crate) fn session(&self) -> &str {
        self.frames.iter().find_map(|f| f["session"].as_str()).unwrap_or("")
    }
}

pub(crate) async fn run(h: &Harness, token: &str, node: ServerId, account: &str, frame: Value, input: &[u8]) -> Ran {
    let url = format!("{}/api/v1/servers/{node}/exec?login={account}", h.base.replacen("http", "ws", 1));
    let mut req = url.into_client_request().unwrap();
    req.headers_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
    let mut ws = tokio_tungstenite::connect_async(req).await.unwrap().0;
    ws.send(Message::Text(frame.to_string().into())).await.unwrap();
    let mut ran = Ran::default();

    while let Some(Ok(m)) = ws.next().await {
        match m {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();

                if v["type"] == "ready" {
                    if !input.is_empty() {
                        ws.send(Message::Binary(input.to_vec().into())).await.unwrap();
                    }

                    ws.send(Message::Text(json!({"type": "eof"}).to_string().into())).await.unwrap();
                }

                ran.frames.push(v);
            }
            Message::Binary(b) => ran.output.push_str(&String::from_utf8_lossy(&b[1..])),
            _ => {}
        }
    }

    ran
}

pub(crate) fn command(text: &str) -> Value {
    json!({ "type": "exec", "command": text })
}

#[tokio::test]
async fn the_history_says_who_ran_what_and_how_it_ended() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let asked = fake_sshd::serve(&h, web).await;
    let token = super::container_shell::api_key(&admin).await;

    let ok = run(&h, &token, web, "deploy", command("PGPASSWORD=hunter2 psql shop"), b"").await;
    assert_eq!((ok.reason(), ok.output.as_str()), ("exited", "PGPASSWORD=hunter2 psql shop\n"), "{ok:?}");
    let failed = run(&h, &token, web, "deploy", command("exit 3"), b"").await;
    let script = "x".repeat(2_000);
    let piped = run(&h, &token, web, "deploy", command("cat"), script.as_bytes()).await;
    assert_eq!(piped.output, script);
    run(&h, &token, web, "deploy", command("cat"), b"short secret").await;
    assert_eq!(asked.all()[1], "deploy: exit 3");

    let path = format!("{SESSIONS}?kind=exec&server={web}");
    let v = super::command_log::until(&admin, &path, |v| {
        v["items"].as_array().is_some_and(|i| i.len() == 4 && i.iter().all(|s| s["outcome"].is_object()))
    })
    .await;
    let by_id = |id: &str| v["items"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap().clone();

    let s = by_id(ok.session());
    assert_eq!((s["login"].as_str(), s["source_ip"].as_str()), (Some("deploy"), Some("127.0.0.1")), "{s}");
    assert!(!s.to_string().contains("hunter2"), "secrets are masked: {s}");
    assert_eq!((&s["sent"]["length"], &s["sent"]["truncated"]), (&json!(28), &json!(false)));
    assert_eq!((&s["outcome"]["exit_status"], &s["outcome"]["bytes_out"]), (&json!(0), &json!(29)));

    let s = by_id(piped.session());
    assert_eq!(s["outcome"]["stdin_sha256"], forge_secrets::crypto::sha256_hex(script.as_bytes()));
    assert!(v["items"][0]["outcome"].get("stdin_sha256").is_none(), "a short input may be a password");

    // Search and failures.
    let (_, v) = admin.get(&format!("{SESSIONS}?failed=true&user={ADMIN_EMAIL}")).await;
    let ids: Vec<&str> = v["items"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [failed.session()]);
    let (_, v) = admin.get(&format!("{SESSIONS}?q=PSQL")).await;
    assert_eq!(v["items"][0]["id"], ok.session());

    // The audit log masks it as well, and says how long a cut command was.
    run(&h, &token, web, "deploy", command(&format!("echo {}", "a".repeat(5_000))), b"").await;
    let (_, log) = admin.get("/api/v1/audit?action=terminal.exec").await;
    assert!(!log.to_string().contains("hunter2"), "{log}");
    let cut = &log[0]["details"];
    assert_eq!((&cut["command_truncated"], &cut["command_length"]), (&json!(true), &json!(5_005)), "{cut}");
    assert_eq!(cut["command_sha256"].as_str().map(str::len), Some(64));
}

#[tokio::test]
async fn only_the_history_right_shows_other_peoples_commands() {
    let h = start().await;
    let admin = admin(&h).await;
    let ops = operator(&h, &admin, "ops@example.com").await;

    assert_eq!(ops.get(SESSIONS).await.0, StatusCode::FORBIDDEN);
    let (s, _) = ops.get(&format!("{SESSIONS}?user=somebody@example.com")).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "refused before the name is looked up");
    assert_eq!(ops.get(&format!("{SESSIONS}?mine=true")).await.0, StatusCode::OK);
    assert_eq!(admin.get(&format!("{SESSIONS}?user=ghost@example.com")).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_command_may_finish_after_its_window() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    fake_sshd::serve(&h, web).await;
    let (s, v) = admin.put("/api/v1/remote-access/login-policy", json!({ "mode": "report" })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (ops, token) = short_access(&h, &admin, web, 15).await;

    // `wait 5` ends by itself, after the access.
    let ran = run(&h, &token, web, "deploy", command("wait 5"), b"").await;
    assert_eq!(ran.reason(), "exited", "{ran:?}");
    let notice = ran.frames.iter().find(|f| f["type"] == "notice").unwrap();
    assert!(notice["message"].as_str().unwrap().contains("may go on"), "{notice}");

    // Outside of the window nothing new starts, and the refusal says when.
    let url = format!("/api/v1/servers/{web}/terminal/check?login=deploy");
    let (s, e) = ops.get(&url).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert!(e["detail"].as_str().unwrap().contains("It opens next on"), "{e}");
    let (_, mine) = ops.get("/api/v1/remote-access/access").await;
    assert!(mine["nodes"][0]["closed"].as_str().unwrap().contains("Night maintenance"), "{mine}");
}

#[tokio::test]
async fn without_minutes_to_finish_a_command_ends_with_its_window() {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    fake_sshd::serve(&h, web).await;
    admin.put("/api/v1/remote-access/login-policy", json!({ "mode": "report" })).await;
    let (_, token) = short_access(&h, &admin, web, 0).await;

    let ran = run(&h, &token, web, "deploy", command("sleep"), b"").await;
    assert_eq!(ran.reason(), "window_closed", "{ran:?}");
    super::command_log::until(&admin, &format!("{SESSIONS}?failed=true"), |v| {
        v["items"][0]["outcome"]["reason"] == "window_closed" && v["items"][0]["outcome"].get("exit_status").is_none()
    })
    .await;
}
