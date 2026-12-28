//! Rules, approvals and break-glass (D-336) against a node that answers:
//! what a rule holds back never reaches the node without what it asks for.

use forge_core::ServerId;
use futures::{SinkExt, StreamExt};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::container_shell::{Socket, api_key};
use super::login_grants::{admin, node, operator, start};
use super::remote_commands::{Ran, command, run};
use super::{command_log, fake_sshd};
use crate::common::*;

const RULES: &str = "/api/v1/remote-access/rules";
const REQUESTS: &str = "/api/v1/remote-access/requests";
const BREAK_GLASS: &str = "/api/v1/remote-access/break-glass";

/// Two people, a node, and grants that only report.
struct Stage {
    h: Harness,
    admin: Client,
    ops: Client,
    token: String,
    web: ServerId,
    asked: fake_sshd::Asked,
}

async fn stage() -> Stage {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let asked = fake_sshd::serve(&h, web).await;
    let (s, v) = admin.put("/api/v1/remote-access/login-policy", json!({ "mode": "report" })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let ops = operator(&h, &admin, "ops@example.com").await;
    let token = api_key(&ops).await;

    Stage { h, admin, ops, token, web, asked }
}

impl Stage {
    async fn rule(&self, body: Value) -> Value {
        let (s, v) = self.admin.post(RULES, body).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");

        v
    }

    /// Sends a command as a client that can be asked.
    async fn send(&self, text: &str) -> Socket {
        let url =
            format!("{}/api/v1/servers/{}/exec?login=deploy&ask=true", self.h.base.replacen("http", "ws", 1), self.web);
        let mut req = url.into_client_request().unwrap();
        req.headers_mut().insert("authorization", format!("Bearer {}", self.token).parse().unwrap());
        let mut ws = tokio_tungstenite::connect_async(req).await.unwrap().0;
        say(&mut ws, command(text)).await;

        ws
    }

    /// Sends `text`, answers `held` with `answer` and gives `input`; returns
    /// the connection once it waits, or how it ended.
    async fn ask(&self, text: &str, answer: Value, input: &[u8]) -> (Socket, Ran) {
        let mut ws = self.send(text).await;
        let mut ran = Ran::default();
        follow(&mut ws, &mut ran, Some(&answer), input).await;

        (ws, ran)
    }
}

async fn say(ws: &mut Socket, v: Value) {
    ws.send(Message::Text(v.to_string().into())).await.unwrap();
}

/// Reads until the first `waiting` frame or the end. Later `waiting` frames
/// are read over when `answer` is `None`.
async fn follow(ws: &mut Socket, ran: &mut Ran, answer: Option<&Value>, input: &[u8]) {
    while let Some(Ok(m)) = ws.next().await {
        match m {
            Message::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                ran.frames.push(v.clone());

                match (v["type"].as_str().unwrap(), answer) {
                    ("held", Some(a)) => say(ws, a.clone()).await,
                    ("send_input", _) => {
                        ws.send(Message::Binary(input.to_vec().into())).await.unwrap();
                        say(ws, json!({ "type": "eof" })).await;
                    }
                    ("waiting", Some(_)) => return,
                    ("ready", _) => say(ws, json!({ "type": "eof" })).await,
                    _ => {}
                }
            }
            Message::Binary(b) => ran.output.push_str(&String::from_utf8_lossy(&b[1..])),
            _ => {}
        }
    }
}

fn answer(reason: &str) -> Value {
    json!({ "type": "answer", "reason": reason, "wait": true })
}

fn frame<'a>(ran: &'a Ran, kind: &str) -> &'a Value {
    ran.frames.iter().find(|f| f["type"] == kind).unwrap_or(&Value::Null)
}

fn needs_approval() -> Value {
    json!({
        "name": "Reading files", "result": "approve",
        "matches": { "kind": "program", "names": ["cat", "echo"] },
    })
}

#[tokio::test]
async fn a_blocked_command_never_reaches_the_node() {
    let t = stage().await;
    t.rule(json!({ "name": "No docker", "result": "block", "matches": { "kind": "program", "names": ["docker"] } }))
        .await;

    for hidden in ["docker ps", "sudo docker ps", "sh -c 'docker ps'", "true; /usr/bin/docker ps"] {
        let ran = run(&t.h, &t.token, t.web, "deploy", command(hidden), b"").await;
        assert_eq!(ran.reason(), "blocked_by_rule", "{hidden}: {ran:?}");
        assert_eq!(frame(&ran, "error")["code"], "blocked_by_rule");
        assert!(frame(&ran, "error")["message"].as_str().unwrap().contains("No docker"), "{ran:?}");
    }

    let ran = run(&t.h, &t.token, t.web, "deploy", command("uptime"), b"").await;
    assert_eq!((ran.reason(), t.asked.all()), ("exited", vec!["deploy: uptime".to_owned()]));
    let (_, log) = t.admin.get("/api/v1/audit?action=terminal.exec").await;
    assert_eq!(log.as_array().unwrap().iter().filter(|e| e["outcome"] == "denied").count(), 4, "{log}");
}

#[tokio::test]
async fn an_approval_is_for_one_command_with_its_input_once() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let (mut ws, mut ran) = t.ask("cat", answer("CHG-1"), b"max_connections = 200\n").await;

    let held = frame(&ran, "held");
    assert_eq!((&held["needs"], &held["break_glass"]), (&json!("approval"), &json!(false)), "{held}");
    let id = frame(&ran, "waiting")["request"].as_str().unwrap().to_owned();
    assert!(t.asked.all().is_empty(), "nothing ran yet");

    // Neither the requester nor an API key can approve it.
    let approve = format!("{REQUESTS}/{id}/approve");
    let (s, e) = t.ops.post(&approve, json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    let key = api_key(&t.admin).await;
    let with_key = reqwest::Client::new().post(format!("{}{approve}", t.h.base)).bearer_auth(key);
    let r = with_key.json(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    assert!(r.text().await.unwrap().contains("sign in yourself"));

    let (_, list) = t.admin.get(&format!("{REQUESTS}?status=pending")).await;
    let r = &list[0];
    assert_eq!((&r["yours"], &r["command"], &r["stdin_bytes"]), (&json!(true), &json!("cat"), &json!(22)), "{r}");
    assert_eq!((&r["requester"]["name"], &r["reason"]), (&json!("ops@example.com"), &json!("CHG-1")), "{r}");

    let (s, v) = t.admin.post(&approve, json!({ "note": "go ahead" })).await;
    assert_eq!((s, &v["status"]), (StatusCode::OK, &json!("approved")), "{v}");
    follow(&mut ws, &mut ran, None, b"").await;
    assert_eq!((ran.reason(), ran.output.as_str()), ("exited", "max_connections = 200\n"), "{ran:?}");

    // The history and the audit log name the approval.
    let (_, r) = t.ops.get(&format!("{REQUESTS}/{id}")).await;
    assert_eq!((&r["status"], &r["session"]), (&json!("used"), &json!(ran.session())), "{r}");
    let path = format!("/api/v1/command-log/sessions?session={}", ran.session());
    command_log::until(&t.admin, &path, |v| v["items"][0]["approval"] == id.as_str()).await;
    let (_, log) = t.admin.get("/api/v1/audit?action=terminal.exec").await;
    assert_eq!(log[0]["details"]["approval"], id.as_str(), "{log}");

    // The same again needs another approval, and so does other input.
    let (_, again) = t.ask("cat", answer("CHG-1"), b"max_connections = 200\n").await;
    let second = frame(&again, "waiting")["request"].as_str().unwrap().to_owned();
    let (_, other) = t.ask("cat", answer("CHG-1"), b"max_connections = 9\n").await;
    let third = frame(&other, "waiting")["request"].as_str().unwrap();
    assert!(id != second && second != third);
    assert_eq!(t.asked.all().len(), 1);
}

#[tokio::test]
async fn two_connections_cannot_use_one_approval() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let (mut a, mut first) = t.ask("echo once", answer(""), b"").await;
    let (mut b, mut second) = t.ask("echo once", answer(""), b"").await;
    let id = frame(&first, "waiting")["request"].clone();
    assert_eq!(id, frame(&second, "waiting")["request"], "the same request");

    let (s, v) = t.admin.post(&format!("{REQUESTS}/{}/approve", id.as_str().unwrap()), json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    tokio::join!(follow(&mut a, &mut first, None, b""), follow(&mut b, &mut second, None, b""));

    let mut ends = [first.reason(), second.reason()];
    ends.sort_unstable();
    assert_eq!(ends, ["approval_used", "exited"], "{first:?} {second:?}");
    assert_eq!(t.asked.all(), ["deploy: echo once"]);
}

#[tokio::test]
async fn a_client_may_come_back_for_its_approval() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let leave = json!({ "type": "answer", "wait": false });
    let (mut ws, mut ran) = t.ask("echo later", leave.clone(), b"").await;
    follow(&mut ws, &mut ran, None, b"").await;
    assert_eq!(ran.reason(), "approval_pending", "{ran:?}");
    let id = frame(&ran, "waiting")["request"].as_str().unwrap().to_owned();
    t.admin.post(&format!("{REQUESTS}/{id}/approve"), json!({})).await;

    let (_, ran) = t.ask("echo later", leave.clone(), b"").await;
    assert_eq!((ran.reason(), ran.output.as_str()), ("exited", "echo later\n"), "{ran:?}");

    // One "no" ends a request, and its note reaches the requester.
    let (mut ws, mut ran) = t.ask("echo other", answer(""), b"").await;
    let id = frame(&ran, "waiting")["request"].as_str().unwrap().to_owned();
    let (s, _) = t.admin.post(&format!("{REQUESTS}/{id}/deny"), json!({ "note": "not today" })).await;
    assert_eq!(s, StatusCode::OK);
    follow(&mut ws, &mut ran, None, b"").await;
    assert_eq!(ran.reason(), "approval_denied");
    assert!(frame(&ran, "error")["message"].as_str().unwrap().contains("not today"), "{ran:?}");

    // Access that ends takes the approval with it.
    let (mut ws, mut ran) = t.ask("echo gone", answer(""), b"").await;
    let id = frame(&ran, "waiting")["request"].as_str().unwrap().to_owned();
    let (_, bindings) = t.admin.get("/api/v1/role-bindings").await;
    let user = t.h.app.state.remote.directory.find_user("ops@example.com").await.unwrap().to_string();
    let binding = bindings.as_array().unwrap().iter().find(|b| b["user_id"] == user.as_str()).unwrap();
    let path = format!("/api/v1/role-bindings/{}", binding["id"].as_str().unwrap());
    assert!(t.admin.call(Method::DELETE, &path, None).await.0.is_success());
    t.admin.post(&format!("{REQUESTS}/{id}/approve"), json!({})).await;
    follow(&mut ws, &mut ran, None, b"").await;
    assert_eq!(ran.reason(), "forbidden", "{ran:?}");
    assert_eq!(t.asked.all(), ["deploy: echo later"]);
}

#[tokio::test]
async fn an_older_client_hears_what_to_do() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let because = json!({ "name": "Say why", "result": "reason", "matches": { "kind": "program", "names": ["df"] } });
    t.rule(because).await;

    let ran = run(&t.h, &t.token, t.web, "deploy", command("cat /etc/hosts"), b"").await;
    assert_eq!(ran.reason(), "approval_required", "{ran:?}");
    assert!(frame(&ran, "error")["message"].as_str().unwrap().contains("update the Forge CLI"));
    let ran = run(&t.h, &t.token, t.web, "deploy", command("df -h"), b"").await;
    assert_eq!(ran.reason(), "reason_required", "{ran:?}");

    // A reason alone waits for nobody.
    let (_, ran) = t.ask("df -h", answer("disk alarm"), b"").await;
    assert_eq!(ran.reason(), "exited", "{ran:?}");
    let (_, ran) = t.ask("df -h", answer(" "), b"").await;
    assert_eq!(ran.reason(), "reason_required", "{ran:?}");
    assert_eq!(t.asked.all(), ["deploy: df -h"]);
}

#[tokio::test]
async fn break_glass_is_a_right_of_its_own_and_is_reviewed() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let emergency = json!({ "type": "answer", "reason": "shop is down", "break_glass": true });
    let (_, ran) = t.ask("echo now", emergency.clone(), b"").await;
    assert_eq!(ran.reason(), "refused", "{ran:?}");
    assert!(t.asked.all().is_empty(), "an operator does not have it");

    let profile = json!({ "name": "Emergency", "actions": ["terminal.open", "remote.break_glass", "view"] });
    let (s, p) = t.admin.post("/api/v1/access/profiles", profile).await;
    assert_eq!(s, StatusCode::CREATED, "{p}");
    let id = p["profile"]["id"].as_str().or(p["id"].as_str()).unwrap();
    let assign = json!({ "login": "ops@example.com", "profile_id": id, "scope": format!("server:{}", t.web) });
    let (s, v) = t.admin.post("/api/v1/access/assignments", assign).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");

    let silent = json!({ "type": "answer", "break_glass": true });
    let (_, ran) = t.ask("echo now", silent, b"").await;
    assert_eq!(ran.reason(), "reason_required", "{ran:?}");
    let (_, ran) = t.ask("echo now", emergency, b"").await;
    assert_eq!(ran.reason(), "exited", "{ran:?}");
    assert_eq!(frame(&ran, "held")["break_glass"], true);

    let (_, alarms) = t.admin.get("/api/v1/alarms?state=firing").await;
    assert!(alarms.to_string().contains("terminal.break_glass"), "{alarms}");
    let review = format!("{BREAK_GLASS}/{}/review", ran.session());
    let (s, _) = t.ops.post(&review, json!({ "note": "fine" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = t.admin.post(&review, json!({ "note": "restart was right" })).await;
    assert_eq!((s, &v["reason"]), (StatusCode::OK, &json!("shop is down")), "{v}");
    let (_, open) = t.admin.get(&format!("{BREAK_GLASS}?open=true")).await;
    assert_eq!(open, json!([]));
}

#[tokio::test]
async fn more_time_after_a_window_is_given_on_one_node_only() {
    let t = stage().await;
    let user = t.h.app.state.remote.directory.find_user("ops@example.com").await.unwrap().to_string();
    let (_, bindings) = t.admin.get("/api/v1/role-bindings").await;
    let binding = bindings.as_array().unwrap().iter().find(|b| b["user_id"] == user.as_str()).unwrap();
    let path = format!("/api/v1/role-bindings/{}", binding["id"].as_str().unwrap());
    assert!(t.admin.call(Method::DELETE, &path, None).await.0.is_success());
    let extend = json!({ "server_id": t.web, "minutes": 30, "reason": "migration runs late" });
    let (s, _) = t.ops.post("/api/v1/remote-access/extensions", extend.clone()).await;
    assert_eq!(s, StatusCode::CONFLICT, "without a window there is nothing to extend");

    // A window on every node that closed within the last minute.
    let now = t.h.app.state.remote.clock.now().0.div_euclid(60_000).rem_euclid(1_440);
    let hours = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1_440) / 60, m.rem_euclid(1_440) % 60);
    let (_, profiles) = t.admin.get("/api/v1/access/profiles").await;
    let operator = profiles.as_array().unwrap().iter().find(|p| p["name"] == "Operator").unwrap();
    let assign = json!({
        "login": "ops@example.com", "profile_id": operator["id"], "scope": format!("workspace:{}", t.h.default_org),
        "window": { "name": "Night", "start": hours(now - 120), "end": hours(now), "zone": "UTC" },
    });
    let (s, v) = t.admin.post("/api/v1/access/assignments", assign).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let check = format!("/api/v1/servers/{}/terminal/check?login=deploy", t.web);
    assert_eq!(t.ops.get(&check).await.0, StatusCode::FORBIDDEN);

    let (s, r) = t.ops.post("/api/v1/remote-access/extensions", extend).await;
    assert_eq!((s, &r["kind"]), (StatusCode::CREATED, &json!("extension")), "{r}");
    let approve = format!("{REQUESTS}/{}/approve", r["id"].as_str().unwrap());
    let (s, v) = t.admin.post(&approve, json!({})).await;
    assert_eq!((s, &v["status"]), (StatusCode::OK, &json!("used")), "{v}");
    assert_eq!(t.ops.get(&check).await.0, StatusCode::OK);

    let (_, all) = t.admin.get("/api/v1/access/assignments").await;
    let new = all.as_array().unwrap().iter().find(|a| a["expires_at"].is_i64()).unwrap();
    assert!(new["scope"].to_string().contains(&t.web.to_string()), "{new}");
    let left = new["expires_at"].as_i64().unwrap() - new["created_at"].as_i64().unwrap();
    assert_eq!(left, 30 * 60_000);
}

#[tokio::test]
async fn rules_are_kept_by_those_who_may_and_can_be_tried() {
    let t = stage().await;
    let (s, _) = t.ops.post(RULES, needs_approval()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let broken =
        json!({ "name": "x", "result": "block", "matches": { "kind": "program", "names": ["a"], "arguments": "(" } });
    assert_eq!(
        t.admin.post(RULES, broken).await.0,
        StatusCode::UNPROCESSABLE_ENTITY,
        "a rule nobody can read is refused"
    );

    let (s, examples) = t.admin.post(&format!("{RULES}/examples"), Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    assert!(examples.as_array().unwrap().iter().all(|r| r["enabled"] == false), "{examples}");

    // As they are they say nothing; switched on, one of them would.
    let mut delete = json!({ "server_id": t.web, "account": "root", "command": "rm -rf /srv/shop" });
    let (_, now) = t.admin.post(&format!("{RULES}/test"), delete.clone()).await;
    delete["all_rules"] = json!(true);
    let (_, all) = t.admin.post(&format!("{RULES}/test"), delete).await;
    assert_eq!(now["result"], "allow", "{now}");
    assert_ne!(all["result"], "allow", "{all}");
    let (_, g) = t.admin.post("/api/v1/access/groups", json!({ "name": "Leads" })).await;
    let mut rule = needs_approval();
    rule["approver_group"] = json!("Leads");
    let r = t.rule(rule.clone()).await;

    // Its approvers cannot be deleted from under it.
    let group = format!("/api/v1/access/groups/{}", g["id"].as_str().unwrap());
    let (s, e) = t.admin.call(Method::DELETE, &group, None).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");

    let test = json!({ "server_id": t.web, "account": "deploy", "argv": ["sudo", "cat", "/etc/shadow"] });
    let (s, v) = t.admin.post(&format!("{RULES}/test"), test.clone()).await;
    assert_eq!((s, &v["result"], &v["approvers"]), (StatusCode::OK, &json!("approve"), &json!(1)), "{v}");
    assert_eq!(t.ops.post(&format!("{RULES}/test"), test.clone()).await.0, StatusCode::FORBIDDEN);

    let path = format!("{RULES}/{}", r["id"].as_str().unwrap());
    rule["enabled"] = json!(false);
    let (s, v) = t.admin.put(&path, rule).await;
    assert_eq!((s, &v["enabled"], &v["id"]), (StatusCode::OK, &json!(false), &r["id"]), "{v}");
    assert_eq!(t.admin.post(&format!("{RULES}/test"), test).await.1["result"], "allow");
    assert_eq!(t.admin.call(Method::DELETE, &path, None).await.0, StatusCode::NO_CONTENT);
    assert!(t.admin.call(Method::DELETE, &group, None).await.0.is_success());
    assert!(t.asked.all().is_empty(), "trying a rule runs nothing");
}

#[tokio::test]
async fn nothing_runs_that_the_audit_log_cannot_name() {
    let t = stage().await;
    let pool = t.h.app.state.store.pool();
    sqlx::query("ALTER TABLE audit_log RENAME TO audit_log_away").execute(pool).await.unwrap();

    let ran = run(&t.h, &t.token, t.web, "deploy", command("uptime"), b"").await;
    assert_eq!(ran.reason(), "not_audited", "{ran:?}");
    assert!(t.asked.all().is_empty());
}

#[tokio::test]
async fn a_rule_can_hold_for_one_node() {
    let t = stage().await;
    let other = node(&t.h, "web-2").await;
    let mut rule = needs_approval();
    rule["scope"] = json!(format!("server:{other}"));
    let r = t.rule(rule).await;
    assert_eq!(r["scope"]["id"], other.to_string(), "{r}");

    for (server, result) in [(other, "approve"), (t.web, "allow")] {
        let test = json!({ "server_id": server, "account": "deploy", "command": "cat /etc/hosts" });
        assert_eq!(t.admin.post(&format!("{RULES}/test"), test).await.1["result"], result);
    }

    let (s, v) = t
        .ops
        .post(
            RULES,
            json!({ "name": "x", "result": "allow", "scope": format!("server:{other}"), "matches": { "kind": "any" } }),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
}

/// A client that tells its window size while it is held asked for nothing.
#[tokio::test]
async fn only_an_answer_answers() {
    let t = stage().await;
    t.rule(needs_approval()).await;
    let sees = |v: Value| v["approvals"] == true;
    assert!(sees(t.admin.get("/api/v1/me/capabilities").await.1), "an approver");
    assert!(!sees(t.ops.get("/api/v1/me/capabilities").await.1));

    let mut ws = t.send("cat /etc/hosts").await;
    say(&mut ws, json!({ "type": "resize", "cols": 100, "rows": 40 })).await;
    say(&mut ws, json!({ "type": "eof" })).await;
    let mut ran = Ran::default();
    follow(&mut ws, &mut ran, None, b"").await;
    assert_eq!(frame(&ran, "error")["code"], "reason_required", "{ran:?}");
    assert_eq!(t.admin.get(REQUESTS).await.1, json!([]));

    // The size alone is read over, and the answer still counts.
    let mut ws = t.send("cat /etc/hosts").await;
    say(&mut ws, json!({ "type": "resize", "cols": 100, "rows": 40 })).await;
    let mut ran = Ran::default();
    follow(&mut ws, &mut ran, Some(&answer("look at the names")), b"").await;
    assert_eq!(t.admin.get(REQUESTS).await.1.as_array().unwrap().len(), 1, "{ran:?}");
    assert!(sees(t.ops.get("/api/v1/me/capabilities").await.1), "a request of their own");
}
