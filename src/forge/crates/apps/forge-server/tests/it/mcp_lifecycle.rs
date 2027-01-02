//! The MCP release and service tools on a service that really runs: what goes
//! straight to the node, what waits, and what the person who approves sees.

use std::sync::atomic::Ordering;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;
use crate::mcp::{approval, connected, pending, rpc_ok, scoped, start_mcp_with};
use crate::rollout_slots::{Node, finished};

struct Live {
    h: Harness,
    web: Client,
    node: Node,
    service: String,
    server: String,
    env: String,
}

/// A service that runs release 1 on `lab-a`, with every MCP tool on.
async fn live(protected: bool) -> Live {
    let h = start_mcp_with(|c| {
        c.mcp.lifecycle_tools = true;
        c.mcp.preview_tools = true;
    })
    .await;
    let web = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = crate::app_deploy::node(&h, "lab-a").await;
    let (_, cluster) = web.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, project) = web.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let env = json!({
        "name": "shop-live", "protected": protected, "cluster_id": cluster["id"], "project_id": project["id"],
    });
    let (s, env) = web.post("/api/v1/environments", env).await;
    assert_eq!(s, StatusCode::CREATED, "{env}");

    let new = json!({
        "environment_id": env["id"], "name": "worker", "runtime": "container", "image": "shop/worker:1",
    });
    let (s, app) = web.post("/api/v1/services", new).await;
    assert_eq!(s, StatusCode::CREATED, "{app}");
    let service = app["id"].as_str().unwrap().to_owned();
    let (s, r) = web.put(&format!("/api/v1/services/{service}/instances"), json!([{ "server_id": server }])).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let node = Node::play(&h, server);
    node.ready.store(true, Ordering::SeqCst);

    let pick = json!({ "follow": true, "strategy": "recreate", "startup_timeout_secs": 1, "stabilization_secs": 0 });
    let (s, v) = web.put(&format!("/api/v1/services/{service}/deploy-strategy"), pick).await;
    assert_eq!(s, StatusCode::OK, "{v}");

    let env = env["id"].as_str().unwrap().to_owned();
    let live = Live { h, web, node, service, server: server.to_string(), env };
    live.deploy(1).await;

    live
}

impl Live {
    /// Deploys the definition as a person would, as release `number`.
    async fn deploy(&self, number: i64) {
        let (s, jobs) = self.web.post(&format!("/api/v1/services/{}/deploy", self.service), json!({})).await;
        assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
        wait_job(&self.web, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(60)).await;
        assert_eq!(self.serving().await, number);
    }

    async fn serving(&self) -> i64 {
        let id = self.service.parse().unwrap();

        forge_core::deploy::DeploymentRepository::current_release(&self.h.app.state.store, id).await.unwrap()
    }

    fn restart(&self) -> Value {
        json!({ "name": "forge_service_instance_action",
                "arguments": { "service": self.service, "node": self.server, "action": "restart" } })
    }

    fn restarts(&self) -> usize {
        self.node.seen.lock().unwrap().iter().filter(|(a, _)| a == "restart").count()
    }

    /// The newest record of a change that ran directly.
    async fn direct(&self) -> Value {
        let (_, list) = self.web.get("/api/v1/approvals").await;

        list["approvals"].as_array().unwrap().iter().find(|a| a["kind"] == "mcp.auto").unwrap().clone()
    }
}

#[tokio::test]
async fn an_agent_restarts_a_service_directly_and_hears_when_it_fails() {
    let l = live(false).await;
    let access = connected(&l.h, &l.web, "auto").await;

    let r = rpc_ok(&l.h, &access, "tools/call", l.restart()).await;
    assert_eq!(r["result"]["structuredContent"]["status"], "succeeded", "{r}");
    assert_eq!((l.restarts(), pending(&l.web).await), (1, 0));
    let a = l.direct().await;
    assert_eq!(a["status"], "executed", "{a}");
    assert!(a["summary"].as_str().unwrap().contains("service worker, node lab-a, environment shop-live"), "{a}");

    // The REST call answers 200 for a job that failed; the agent and the
    // record say that it failed, without the password in the message.
    l.node.stuck.store(true, Ordering::SeqCst);
    let r = rpc_ok(&l.h, &access, "tools/call", l.restart()).await;
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(r.to_string().contains("the action failed") && !r.to_string().contains("s3cret"), "{r}");
    let a = l.direct().await;
    assert_eq!(a["status"], "failed", "{a}");
    assert!(!a.to_string().contains("s3cret"), "{a}");
}

#[tokio::test]
async fn a_restart_in_a_protected_environment_waits_and_then_runs_once() {
    let l = live(true).await;
    let access = connected(&l.h, &l.web, "auto").await;

    let r = rpc_ok(&l.h, &access, "tools/call", l.restart()).await;
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap_or_else(|| panic!("queued: {r}"));
    assert_eq!(l.restarts(), 0, "nothing runs before a person decides");

    let (s, a) = l.web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, &a["status"]), (StatusCode::OK, &json!("executed")), "{a}");
    assert_eq!(l.restarts(), 1);

    let (s, _) = l.web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, l.restarts()), (StatusCode::CONFLICT, 1), "an approval runs once");
}

#[tokio::test]
async fn an_approved_rollback_names_what_it_changes_and_runs() {
    let mut l = live(false).await;
    let (_, list) = l.web.get("/api/v1/services").await;
    let version = list.as_array().unwrap().iter().find(|a| a["id"] == json!(l.service)).unwrap()["version"].clone();
    let edit = json!({
        "environment_id": l.env, "name": "worker", "runtime": "container", "image": "shop/worker:2", "version": version,
    });
    let (s, e) = l.web.put(&format!("/api/v1/services/{}", l.service), edit).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    l.deploy(2).await;

    // A connection limited to this environment finds the release itself.
    let access = scoped(&l.h, &l.web, json!({ "environments": [l.env] })).await;
    let releases = json!({ "name": "forge_list_releases", "arguments": { "service": l.service } });
    let r = rpc_ok(&l.h, &access, "tools/call", releases).await;
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("\"number\":1"), "{r}");

    let back = json!({ "name": "forge_rollback_release", "arguments": { "service": l.service, "release": 1 } });
    let r = rpc_ok(&l.h, &access, "tools/call", back).await;
    let id = r["result"]["structuredContent"]["approval_id"].as_str().unwrap_or_else(|| panic!("queued: {r}"));
    assert_eq!(l.serving().await, 2, "nothing runs before a person decides");

    // The person reads names from Forge's records, not ids.
    let a = approval(&l.web, id).await;
    let facts = &a["request"]["facts"];
    assert_eq!((&facts["service"], &facts["project"]), (&json!("worker"), &json!("shop")), "{a}");
    assert_eq!(facts["environment"], "shop-live");
    assert_eq!((&facts["release"]["number"], &facts["release"]["artifact"]), (&json!(1), &json!("shop/worker:1")));
    assert_eq!((&facts["serving"]["number"], &facts["serving"]["artifact"]), (&json!(2), &json!("shop/worker:2")));

    // The agent's own view of its request leaves them out.
    let status = json!({ "name": "forge_approval_status", "arguments": { "approval": id } });
    let r = rpc_ok(&l.h, &access, "tools/call", status).await;
    assert!(!r.to_string().contains("shop/worker"), "{r}");

    // Moving a service to another release takes a session verified with MFA,
    // as it does in the console; the refusal leaves the request open.
    let (s, a) = l.web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, &a["title"]), (StatusCode::FORBIDDEN, &json!("step_up_required")), "{a}");
    assert_eq!((l.serving().await, pending(&l.web).await), (2, 1));
    crate::edge_security::step_up(&mut l.web).await;

    let (s, a) = l.web.post(&format!("/api/v1/approvals/{id}/approve"), json!({})).await;
    assert_eq!((s, &a["status"]), (StatusCode::OK, &json!("executed")), "{a}");
    let done = finished(&l.web, &a["result"]).await;
    assert_eq!(done["state"], "succeeded", "{done}");
    assert_eq!(l.serving().await, 1);
}

/// A connection limited to one environment of a project does not learn of
/// the project's other ones.
#[tokio::test]
async fn a_limited_connection_sees_only_its_environments_of_a_project() {
    let l = live(false).await;
    let (_, projects) = l.web.get("/api/v1/projects").await;
    let project = projects.as_array().unwrap().iter().find(|p| p["name"] == "shop").unwrap().clone();
    let other = json!({
        "name": "shop-secret", "protected": true, "project_id": project["id"],
        "cluster_id": project["environments"][0]["cluster_id"],
    });
    let (s, other) = l.web.post("/api/v1/environments", other).await;
    assert_eq!(s, StatusCode::CREATED, "{other}");

    let list = json!({ "name": "forge_list_projects", "arguments": {} });
    let access = scoped(&l.h, &l.web, json!({ "environments": [l.env] })).await;
    let r = rpc_ok(&l.h, &access, "tools/call", list.clone()).await.to_string();
    assert!(r.contains("shop-live") && !r.contains("shop-secret") && !r.contains("service_count"), "{r}");

    // Naming the project covers all of it.
    let access = scoped(&l.h, &l.web, json!({ "projects": [project["id"]] })).await;
    let r = rpc_ok(&l.h, &access, "tools/call", list).await.to_string();
    assert!(r.contains("shop-live") && r.contains("shop-secret") && r.contains("service_count"), "{r}");
}
