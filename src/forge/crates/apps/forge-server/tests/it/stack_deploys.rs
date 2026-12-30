//! D-353: what a node keeps running after a deploy it rejected is on record,
//! so alert rules see it.

use std::time::Duration;

use forge_core::ServerId;
use forge_core::model::InstanceStatus;
use forge_core::ports::ServiceRepository;
use forge_core::tags::FactsRepository;
use forge_proto::messages::{CommandBody, CommandResult, command_body::Command};
use prost::Message;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::app_deploy::node;
use crate::common::*;

const SHOP: &str = "services:\n  web: { image: \"nginx:1.27\" }\n  worker: { image: \"ghcr.io/example/worker:1\" }\n";

/// Plays an agent whose `docker compose up` fails after it started `web`.
fn half_deploying_node(h: &Harness, server: ServerId) -> tokio::task::JoinHandle<()> {
    let hub = h.app.state.hub.clone();

    // The first poll happens here, so the server sees a connected agent at once.
    assert!(hub.take(server, 1).is_empty());

    tokio::spawn(async move {
        let wake = hub.notifier(server);

        loop {
            for cmd in hub.take(server, 16) {
                let body = CommandBody::decode(cmd.body.as_slice()).unwrap();
                let op: Value = match body.command {
                    Some(Command::StackAction(a)) => serde_json::from_str(&a.op_json).unwrap(),
                    _ => Value::Null,
                };

                let (ok, output, error) = if op["op"] == "ps" {
                    let web = json!({ "name": "p-web-1", "service": "web", "state": "running", "image": "nginx:1.27", "ports": [] });

                    (true, json!({ "services": [web] }).to_string(), String::new())
                } else {
                    (false, String::new(), "worker: the image was not found".to_owned())
                };

                let operation_id = body.operation_id;
                hub.resolve(server, CommandResult { operation_id, ok, output, error, ..Default::default() });
            }

            wake.notified().await;
        }
    })
}

#[tokio::test]
async fn a_failed_deploy_registers_what_runs() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-a").await;
    h.app.state.store.put_facts(server, &json!({ "docker": "27.0" }), h.app.state.clock.now()).await.unwrap();
    let agent = half_deploying_node(&h, server);
    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, pr) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let place = json!({ "name": "prod", "cluster_id": cl["id"], "project_id": pr["id"] });
    let (_, env) = admin.post("/api/v1/environments", place).await;
    let body = json!({ "environment_id": env["id"], "server_id": server, "name": "shop", "content": SHOP });
    let (s, stack) = admin.post("/api/v1/stacks", body).await;
    assert_eq!(s, StatusCode::CREATED, "{stack}");
    let id = stack["stack"]["id"].as_str().unwrap();

    // Twice: the second failure finds the service on record.
    for _ in 0..2 {
        let (s, jobs) = admin.post(&format!("/api/v1/stacks/{id}/deploy"), json!({})).await;
        assert_eq!(s, StatusCode::ACCEPTED, "{jobs}");
        let done = wait_job(&admin, jobs[0]["id"].as_str().unwrap(), Duration::from_secs(30)).await;
        assert_eq!(done["status"], "failed", "{done}");
        assert!(done["last_error"].as_str().unwrap().contains("the image was not found"), "{done}");

        let services = h.app.state.store.list_services(None).await.unwrap();
        assert_eq!(services.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["shop-web"], "only what runs");
        let on = h.app.state.store.list_instances(services[0].id).await.unwrap();
        assert_eq!(on.len(), 1);
        assert_eq!((on[0].status.clone(), on[0].state.as_deref()), (InstanceStatus::Failed, Some("running")));
        assert!(on[0].last_error.as_deref().unwrap().contains("the image was not found"));
    }

    agent.abort();
}
