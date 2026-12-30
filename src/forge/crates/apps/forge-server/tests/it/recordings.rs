//! Recordings of terminals (D-337): what is recorded, who may watch it, and
//! what happens when recording fails.

use forge_core::model::{InstanceDesired, InstanceRole, InstanceStatus, ServiceInstance};
use forge_core::ports::ServiceRepository;
use forge_core::{ServerId, Timestamp};
use futures::{SinkExt, StreamExt};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::container_shell::api_key;
use super::fake_sshd;
use super::login_grants::{admin, node, operator, start};
use super::remote_commands::{Ran, command, run};
use crate::common::*;

const POLICY: &str = "/api/v1/remote-access/recordings";
const SESSIONS: &str = "/api/v1/command-log/sessions";
const BANNER: &str = "This session is recorded.";

struct Stage {
    h: Harness,
    admin: Client,
    token: String,
    web: ServerId,
    asked: fake_sshd::Asked,
}

async fn stage() -> Stage {
    let h = start().await;
    let admin = admin(&h).await;
    let web = node(&h, "web-1").await;
    let asked = fake_sshd::serve(&h, web).await;
    let token = api_key(&admin).await;

    Stage { h, admin, token, web, asked }
}

impl Stage {
    async fn record(&self, record: &str, required: bool) {
        let (s, v) = self.admin.put(POLICY, json!({ "record": record, "keep_days": 30, "required": required })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }

    /// Opens a terminal, types `text` once it is ready, and closes it when
    /// that was echoed.
    async fn shell(&self, text: &str) -> Ran {
        let url =
            format!("{}/api/v1/servers/{}/terminal?login=deploy", self.h.base.replacen("http", "ws", 1), self.web);
        let mut req = url.into_client_request().unwrap();
        req.headers_mut().insert("authorization", format!("Bearer {}", self.token).parse().unwrap());
        let mut ws = tokio_tungstenite::connect_async(req).await.unwrap().0;
        let mut ran = Ran::default();

        while let Some(Ok(m)) = ws.next().await {
            match m {
                Message::Text(t) => {
                    let v: Value = serde_json::from_str(&t).unwrap();

                    if v["type"] == "ready" {
                        ws.send(Message::Binary(text.as_bytes().to_vec().into())).await.unwrap();
                    }

                    ran.frames.push(v);
                }
                Message::Binary(b) => {
                    ran.output.push_str(&String::from_utf8_lossy(&b));

                    if ran.output.contains(text) {
                        ws.close(None).await.unwrap();
                    }
                }
                _ => {}
            }
        }

        ran
    }

    /// The session's entry, once its recording has its size.
    async fn entry(&self, session: &str) -> Value {
        for _ in 0..500 {
            let (_, v) = self.admin.get(&format!("{SESSIONS}?session={session}")).await;
            let e = v["items"][0].clone();

            if e["ended_at"].is_i64() && (e["recording"].is_null() || e["recording"]["bytes"] != 0) {
                return e;
            }

            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }

        panic!("the session has no end");
    }

    async fn cast(&self, session: &str) -> (StatusCode, String) {
        let r = reqwest::Client::new()
            .get(format!("{}{SESSIONS}/{session}/recording", self.h.base))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap();

        (r.status(), r.text().await.unwrap())
    }
}

#[tokio::test]
async fn a_shell_in_production_is_recorded_and_watching_it_is_a_right() {
    let t = stage().await;
    let ran = t.shell("on staging").await;
    assert!(!ran.output.contains(BANNER) && t.entry(ran.session()).await["recording"].is_null(), "{ran:?}");

    // From now on something of a protected environment runs there.
    let (s, cluster) = t.admin.post("/api/v1/clusters", json!({ "name": "shop" })).await;
    assert!(s.is_success(), "{cluster}");
    let (s, project) = t.admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    assert!(s.is_success(), "{project}");
    let env = json!({
        "name": "production", "cluster_id": cluster["id"], "project_id": project["id"], "protected": true,
    });
    let (s, env) = t.admin.post("/api/v1/environments", env).await;
    assert!(s.is_success(), "{env}");
    let place = json!({ "cluster_id": cluster["id"], "environment_id": env["id"] });
    let (s, v) = t.admin.call(reqwest::Method::PATCH, &format!("/api/v1/servers/{}", t.web), Some(place)).await;
    assert!(s.is_success(), "{v}");
    let ran = t.shell("on production").await;
    assert!(ran.output.starts_with(BANNER), "{ran:?}");
    let id = ran.session();
    let entry = t.entry(id).await;
    assert!(entry["recording"]["cut"].is_null() && entry["recording"]["expires_at"].is_i64(), "{entry}");

    let (s, cast) = t.cast(id).await;
    assert_eq!(s, StatusCode::OK, "{cast}");
    assert!(cast.starts_with("{\"version\":2,\"width\":") && cast.contains("on production"), "{cast}");
    let (_, log) = t.admin.get("/api/v1/audit?action=terminal.replay").await;
    assert_eq!(log[0]["details"]["session"], id, "{log}");

    // The shell on staging was not recorded.
    let (_, all) = t.admin.get(SESSIONS).await;
    let (_, taped) = t.admin.get(&format!("{SESSIONS}?recording=true")).await;
    assert_eq!(all["items"].as_array().unwrap().len(), 2, "{all}");
    assert_eq!((taped["items"].as_array().unwrap().len(), &taped["items"][0]["id"]), (1, &json!(id)), "{taped}");

    // The file says nothing to who only has the disk.
    let folder = &t.h.app.state.remote.command_log.recordings.folder;
    let file = std::fs::read_to_string(folder.join(format!("{id}.rec"))).unwrap();
    assert!(!file.contains("production") && !file.contains("version"), "{file}");

    // A changed file is not shown, and the log says that somebody tried.
    std::fs::write(folder.join(format!("{id}.rec")), "x").unwrap();
    assert_eq!(t.cast(id).await.0, StatusCode::CONFLICT);
    let (_, log) = t.admin.get("/api/v1/audit?action=terminal.replay").await;
    assert_eq!((&log[0]["outcome"], &log[0]["details"]["session"]), (&json!("failure"), &json!(id)), "{log}");

    let ops = operator(&t.h, &t.admin, "ops@example.com").await;
    assert_eq!(ops.get(&format!("{SESSIONS}/{id}/recording")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ops.put(POLICY, json!({ "record": "nowhere", "keep_days": 1, "required": false })).await.0, 403);
    assert_eq!(t.admin.get(&format!("{SESSIONS}/{}/recording", "0".repeat(32))).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn output_of_a_command_is_kept_only_when_a_rule_says_so() {
    let t = stage().await;
    t.record("everywhere", false).await;
    let ran = run(&t.h, &t.token, t.web, "deploy", command("df -h"), b"").await;
    assert_eq!(ran.reason(), "exited", "{ran:?}");
    assert!(t.entry(ran.session()).await["recording"].is_null());

    let rule = json!({
        "name": "Dumps", "result": "allow", "keep_output": true,
        "matches": { "kind": "program", "names": ["df"] },
    });
    let (s, v) = t.admin.post("/api/v1/remote-access/rules", rule).await;
    assert_eq!((s, &v["keep_output"]), (StatusCode::CREATED, &json!(true)), "{v}");
    let ran = run(&t.h, &t.token, t.web, "deploy", command("df -h"), b"").await;
    assert_eq!(ran.output, "df -h\n", "nothing is added to the output");
    assert_eq!(ran.frames[0]["recording"], true, "{ran:?}");
    t.entry(ran.session()).await;
    assert!(t.cast(ran.session()).await.1.contains("df -h"));
}

#[tokio::test]
async fn a_shell_that_cannot_be_recorded_is_refused_or_reported() {
    let t = stage().await;
    t.record("everywhere", true).await;

    // The folder cannot be made: a file has its name.
    std::fs::write(&t.h.app.state.remote.command_log.recordings.folder, b"").unwrap();
    let ran = t.shell("hidden").await;
    assert_eq!(ran.reason(), "not_recorded", "{ran:?}");
    assert!(t.asked.all().is_empty(), "nothing reached the node");
    let (_, log) = t.admin.get("/api/v1/audit?action=terminal.unrecorded").await;
    assert_eq!(log[0]["outcome"], "denied", "{log}");

    t.record("everywhere", false).await;
    let ran = t.shell("seen").await;
    assert!(ran.output.contains("seen") && !ran.output.contains(BANNER), "{ran:?}");

    for _ in 0..500 {
        let (_, alarms) = t.admin.get("/api/v1/alarms?state=firing").await;

        if alarms.to_string().contains("terminal.unrecorded") {
            return;
        }

        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }

    panic!("nobody was told");
}

#[tokio::test]
async fn the_space_for_recordings_has_a_limit() {
    let t = stage().await;
    let (_, v) = t.admin.get(POLICY).await;
    assert_eq!((&v["max_gb"], &v["used_bytes"]), (&json!(10), &json!(0)), "{v}");

    let new = json!({ "record": "everywhere", "keep_days": 30, "required": false, "max_gb": 5 });
    assert_eq!(t.admin.put(POLICY, new).await.0, StatusCode::OK);

    // A client that does not know the limit does not change it.
    t.record("everywhere", false).await;
    let (_, v) = t.admin.get(POLICY).await;
    assert_eq!(v["max_gb"], 5, "{v}");
    let (_, log) = t.admin.get("/api/v1/audit?action=remote.recordings.update").await;
    assert_eq!(log[0]["details"]["to"]["max_gb"], 5, "{log}");

    t.entry(t.shell("seen").await.session()).await;
    let (_, v) = t.admin.get(POLICY).await;
    assert!(v["used_bytes"].as_u64().unwrap() > 0, "{v}");
    let bad = json!({ "record": "everywhere", "keep_days": 30, "required": false, "max_gb": 0 });
    assert_eq!(t.admin.put(POLICY, bad).await.0, StatusCode::UNPROCESSABLE_ENTITY);
}

/// The node has no environment of its own, as in most clusters.
#[tokio::test]
async fn a_protected_service_on_the_node_is_enough_for_rules_and_recordings() {
    let t = stage().await;
    let post = async |path: &str, body: Value| {
        let (s, v) = t.admin.post(path, body).await;
        assert!(s.is_success(), "{path}: {v}");

        v
    };
    let cluster = post("/api/v1/clusters", json!({ "name": "shop" })).await;
    let project = post("/api/v1/projects", json!({ "name": "shop" })).await;
    let env = json!({
        "name": "production", "cluster_id": cluster["id"], "project_id": project["id"], "protected": true,
    });
    let env = post("/api/v1/environments", env).await;
    let place = json!({ "cluster_id": cluster["id"] });
    let (s, v) = t.admin.call(reqwest::Method::PATCH, &format!("/api/v1/servers/{}", t.web), Some(place)).await;
    assert!(s.is_success(), "{v}");
    let service = json!({
        "environment_id": env["id"], "name": "web", "runtime": "systemd", "command": "x", "listen_port": 8080,
    });
    let service = post("/api/v1/services", service).await;

    let rules = [("protected only", json!("workspace"), true), ("by environment", env["id"].clone(), false)];

    for (name, of, protected_only) in &rules {
        let mut rule = json!({
            "name": name, "result": "block", "protected_only": protected_only,
            "matches": { "kind": "program", "names": [if *protected_only { "halt" } else { "reboot" }] },
        });

        if !protected_only {
            rule["scope"] = json!(format!("environment:{}", of.as_str().unwrap()));
        }

        post("/api/v1/remote-access/rules", rule).await;
    }

    let blocked =
        async |c: &str| run(&t.h, &t.token, t.web, "deploy", command(c), b"").await.reason() == "blocked_by_rule";
    assert!(!blocked("halt").await && !blocked("reboot").await, "nothing of it runs there yet");
    assert!(!t.shell("before").await.output.contains(BANNER));

    let instance = ServiceInstance {
        service_id: service["id"].as_str().unwrap().parse().unwrap(),
        server_id: t.web,
        role: InstanceRole::Active,
        status: InstanceStatus::Deployed,
        state: Some("running".into()),
        observed_at: Some(Timestamp(1)),
        last_job_id: None,
        last_error: None,
        updated_at: Timestamp(1),
        desired: InstanceDesired::Running,
        deployed_release: None,
        exit_code: None,
    };
    t.h.app.state.store.put_instance(&instance).await.unwrap();
    assert!(blocked("halt").await && blocked("reboot").await);
    assert!(t.shell("after").await.output.starts_with(BANNER));
}
