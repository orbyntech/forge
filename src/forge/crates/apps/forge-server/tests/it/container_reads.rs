//! `POST /servers/{id}/containers`: reads are answered in the call and leave
//! no job; changes, and an `inspect` that reveals environment values, stay
//! jobs. Authorization is the same for both.

use std::time::{Duration, Instant};

use forge_core::ServerId;
use forge_core::model::{AgentStatus, JobFilter, NodeRole, Server};
use forge_core::ports::{JobRepository, ServerRepository};
use forge_proto::messages::{CommandBody, CommandResult, command_body::Command};
use prost::Message;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// Aborts the answering task when the test ends.
struct Node {
    id: ServerId,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Node {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn node(h: &Harness, name: &str, status: AgentStatus) -> ServerId {
    let server = Server {
        id: ServerId::new(),
        workspace_id: h.default_org.parse().unwrap(),
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: name.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status,
        // Just now, so the online check leaves it alone.
        last_seen_at: Some(h.app.state.clock.now()),
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: h.app.state.clock.now(),
    };
    h.app.state.store.create_server(&server).await.unwrap();

    server.id
}

/// An online node that answers every container operation.
async fn answering_node(h: &Harness, name: &str) -> Node {
    let id = node(h, name, AgentStatus::Online).await;
    let hub = h.app.state.hub.clone();

    let task = tokio::spawn(async move {
        let wake = hub.notifier(id);

        loop {
            for cmd in hub.take(id, 16) {
                let body = CommandBody::decode(cmd.body.as_slice()).unwrap();

                let Some(Command::ContainerAction(c)) = body.command else { continue };

                let (ok, output, error) = match (c.op.as_str(), c.id.as_str()) {
                    (_, "missing") => (false, String::new(), "no such container"),
                    ("logs", _) => (true, "line one\nline two".to_owned(), ""),
                    ("inspect", _) if c.reveal_env => {
                        let env = json!([{ "key": "TOKEN", "value": "s3cret" }]);
                        (true, json!({ "id": "web", "env_keys": ["TOKEN"], "env": env }).to_string(), "")
                    }
                    _ => (true, json!({ "id": c.id }).to_string(), ""),
                };

                let operation_id = body.operation_id;
                hub.resolve(
                    id,
                    CommandResult { operation_id, ok, output, error: error.into(), ..CommandResult::default() },
                );
            }

            let _ = tokio::time::timeout(Duration::from_millis(100), wake.notified()).await;
        }
    });

    Node { id, task }
}

async fn job_count(h: &Harness) -> usize {
    let filter = JobFilter { kind: Some("agent.command".into()), limit: 500, ..JobFilter::default() };

    h.app.state.store.list_jobs(&filter).await.unwrap().len()
}

async fn ask(c: &Client, server: ServerId, body: Value) -> (StatusCode, Value) {
    c.post(&format!("/api/v1/servers/{server}/containers"), body).await
}

#[tokio::test]
async fn reads_leave_no_job_and_changes_do() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let node = answering_node(&h, "lab-a").await;

    let (s, r) = ask(&admin, node.id, json!({ "op": "inspect", "id": "web" })).await;
    assert_eq!((s, r), (StatusCode::OK, json!({ "job_id": null, "status": "succeeded", "result": { "id": "web" } })));

    // Plain text is a result too.
    let (_, r) = ask(&admin, node.id, json!({ "op": "logs", "id": "web", "tail": 10 })).await;
    assert_eq!(r["result"], "line one\nline two", "{r}");

    // A failure on the node is an answer, not an HTTP error.
    let (s, r) = ask(&admin, node.id, json!({ "op": "stats", "id": "missing" })).await;
    assert_eq!((s, r), (StatusCode::OK, json!({ "job_id": null, "status": "failed", "error": "no such container" })));
    assert_eq!(job_count(&h).await, 0);

    let (s, r) = ask(&admin, node.id, json!({ "op": "restart", "id": "web" })).await;
    assert_eq!((s, r["status"].as_str()), (StatusCode::OK, Some("succeeded")), "{r}");
    assert!(r["job_id"].is_string(), "{r}");
    assert_eq!(job_count(&h).await, 1);

    // Revealing environment values: MFA, a job without the values, an audit entry.
    let reveal = json!({ "op": "inspect", "id": "web", "reveal_env": true });
    assert_eq!(ask(&admin, node.id, reveal.clone()).await.0, StatusCode::FORBIDDEN);
    step_up(&mut admin).await;
    let (s, r) = ask(&admin, node.id, reveal).await;
    assert_eq!((s, r["result"]["env"][0]["value"].as_str()), (StatusCode::OK, Some("s3cret")), "{r}");
    assert_eq!(job_count(&h).await, 2);
    let stored = h.app.state.store.get_job(r["job_id"].as_str().unwrap().parse().unwrap()).await.unwrap();
    assert!(!stored.state.to_string().contains("s3cret"), "{}", stored.state);
    let (_, audit) = admin.get("/api/v1/audit?action=container.env.reveal").await;
    assert!(audit.to_string().contains(&stored.id.to_string()), "{audit}");
}

#[tokio::test]
async fn a_read_needs_server_manage_and_a_denial_is_audited() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let node = answering_node(&h, "lab-a").await;
    let ws = format!("workspace:{}", h.default_org);
    let viewer = user_with_role(&h, &admin, "auditor@example.com", "auditor", &ws).await;

    let (s, r) = ask(&viewer, node.id, json!({ "op": "logs", "id": "web" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{r}");
    assert_eq!(job_count(&h).await, 0);

    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    let entries = audit["entries"].as_array().or_else(|| audit.as_array()).cloned().unwrap_or_default();
    let denied = entries.iter().any(|e| {
        e["outcome"] == "denied" && e.to_string().contains(&node.id.to_string()) && e["action"] == "server.manage"
    });
    assert!(denied, "{audit}");
}

#[tokio::test]
async fn a_node_that_is_away_answers_at_once() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    for (name, status, why) in [
        ("lab-b", AgentStatus::Offline, "the node is not connected"),
        ("lab-c", AgentStatus::Revoked, "the node is revoked"),
    ] {
        let id = node(&h, name, status).await;
        let t = Instant::now();
        let (s, r) = ask(&admin, id, json!({ "op": "list" })).await;
        assert_eq!((s, r), (StatusCode::OK, json!({ "job_id": null, "status": "failed", "error": why })));
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        assert!(h.app.state.hub.take(id, 16).is_empty(), "nothing waits for the node");
    }

    assert_eq!(job_count(&h).await, 0);
}
