//! D-352: the same alert rules see every kind of service. A node's reports
//! about a deployed container, an adopted one, a compose stack and a package
//! go in as its heartbeats carry them; each stop raises exactly its own
//! alarms, and each start ends them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use forge_core::model::{Installation, InstallationStatus, Service, ServiceInstance, StackNodeStatus};
use forge_core::ports::{InstallationRepository, ServerRepository, ServiceRepository, SettingsRepository};
use forge_core::stacks::{StackNode, StackRepository};
use forge_core::{InstallationId, ServerId, ServiceId, StackId, Timestamp};
use forge_proto::messages::HealthReport;
use forge_proto::package_states::PackageState;
use forge_server::agent_hub::states::{ReportedStates, record};
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::app_deploy::node;
use crate::common::*;

const SHOP: &str = "services:\n  web:\n    image: nginx:1.27\n    deploy: { replicas: 2 }\n    \
                    depends_on: { migrate: { condition: service_completed_successfully } }\n  \
                    worker: { image: \"ghcr.io/example/worker:1\" }\n  migrate: { image: \"ghcr.io/example/web:1\" }\n";

const STATE: &str = "app.instance.state";
const LIVE: &str = "health.liveness.default";

/// A node with one service of each kind, and what runs on it.
struct Node<'a> {
    h: &'a Harness,
    server: ServerId,
    /// Service id by the name the test uses.
    ids: BTreeMap<&'static str, String>,
    nginx: InstallationId,
    /// Docker state by container; one that is gone is not listed.
    containers: BTreeMap<&'static str, &'static str>,
    nginx_state: &'static str,
}

impl Node<'_> {
    /// What the agent sends every minute and on a change.
    async fn report(&self) {
        let state = &self.h.app.state;
        let now = state.clock.now();
        state.store.record_heartbeat(self.server, now, "0").await.unwrap();
        let docker = |name: &str| self.containers.get(name).copied();
        let exit = |state: &str| (state == "exited").then_some(0);

        let compose: Vec<Value> = [
            ("web", "prod-shop-web-1"),
            ("web", "prod-shop-web-2"),
            ("worker", "prod-shop-worker-1"),
            ("migrate", "prod-shop-migrate-1"),
        ]
        .into_iter()
        .filter_map(|(service, name)| {
            let state = docker(name)?;
            Some(json!({ "name": name, "service": service, "state": state, "container_id": name, "exit_code": exit(state) }))
        })
        .collect();
        let others: Vec<Value> = [("prod/api", "forge-app-prod-api"), ("", "old-db")]
            .into_iter()
            .filter_map(|(app, name)| {
                let state = docker(name)?;
                Some(
                    json!({ "app": app, "name": name, "state": state, "container_id": name, "exit_code": exit(state) }),
                )
            })
            .collect();

        let seen = ReportedStates {
            stacks: Some(json!({ "prod/shop": compose }).to_string()),
            containers: Some((json!(others).to_string(), true)),
            packages: Some(vec![PackageState { installation: self.nginx.to_string(), state: self.nginx_state.into() }]),
        };
        record(state, self.server, seen).await;

        // The agent checks what Forge deployed by itself.
        let up = docker("forge-app-prod-api") == Some("running");
        state.health_area.ingest.ingest(
            self.server,
            vec![HealthReport {
                environment: "prod".into(),
                app: "api".into(),
                purpose: "liveness".into(),
                check: "default".into(),
                state: if up { "passing" } else { "failing" }.into(),
                observed_at_ms: now.0,
                fresh_for_ms: 600_000,
                ..HealthReport::default()
            }],
        );
    }
}

/// The firing alarms as `(subject, resource id)`.
async fn alarms(admin: &Client) -> BTreeSet<(String, String)> {
    let (_, v) = admin.get("/api/v1/alarms?active=true").await;
    let text = |v: &Value| v.as_str().unwrap().to_owned();

    v.as_array().unwrap().iter().map(|a| (text(&a["subject"]), text(&a["resource"]["id"]))).collect()
}

async fn expect_alarms(admin: &Client, what: &str, want: &[(&str, &str)]) {
    let want: BTreeSet<_> = want.iter().map(|(s, id)| ((*s).to_owned(), (*id).to_owned())).collect();
    let end = std::time::Instant::now() + Duration::from_secs(60);

    loop {
        let now = alarms(admin).await;
        if now == want {
            return;
        }

        assert!(std::time::Instant::now() < end, "{what}: {now:?}, not {want:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn create_rule(admin: &Client, scope: &str, subject: &str, bad: &str, good: &str) -> (String, Value) {
    let rule = json!({
        "name": format!("{subject} {bad}"), "severity": "critical", "scope": { "kind": scope }, "subject": subject,
        "spec": {
            "trigger": { "kind": "state_in", "states": [bad] },
            "mode": { "mode": "immediate" },
            "recovery": { "condition": { "kind": "state_in", "states": [good] }, "hold_ms": 0 },
        },
    });
    let (s, v) = admin.post("/api/v1/alert-rules", rule).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");

    (v["id"].as_str().unwrap().to_owned(), v["coverage"].clone())
}

/// Waits until every resource of `rule` has data; health reports are stored
/// in the background.
async fn expect_covered(admin: &Client, rule: &str, total: u64) {
    let end = std::time::Instant::now() + Duration::from_secs(60);

    loop {
        let (_, v) = admin.get(&format!("/api/v1/alert-rules/{rule}")).await;
        let c = &v["coverage"];
        if (c["reporting"].as_u64(), c["total"].as_u64()) == (Some(total), Some(total)) {
            return;
        }

        assert!(std::time::Instant::now() < end, "{c}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The state the service list shows.
async fn listed(admin: &Client, id: &str) -> String {
    let (_, v) = admin.get(&format!("/api/v1/services/{id}")).await;

    v["instances"][0]["state"].as_str().unwrap_or("none").to_owned()
}

/// One deployed and one adopted container, the stack `shop` and Nginx.
async fn set_up<'a>(h: &'a Harness, admin: &Client) -> Node<'a> {
    let store = &h.app.state.store;
    let server = node(h, "lab-a").await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, pr) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let place = json!({ "name": "prod", "cluster_id": cl["id"], "project_id": pr["id"] });
    let (s, env) = admin.post("/api/v1/environments", place).await;
    assert_eq!(s, StatusCode::CREATED, "{env}");
    let body = json!({ "environment_id": env["id"], "server_id": server, "name": "shop", "content": SHOP });
    let (s, stack) = admin.post("/api/v1/stacks", body).await;
    assert_eq!(s, StatusCode::CREATED, "{stack}");
    let stack: StackId = stack["stack"]["id"].as_str().unwrap().parse().unwrap();
    let now = h.app.state.clock.now();
    store.set_deployed_revision(stack, 1).await.unwrap();
    let part = StackNode {
        stack_id: stack,
        server_id: server,
        services: ["migrate", "web", "worker"].map(String::from).to_vec(),
        selected: Vec::new(),
        revision: 1,
        status: StackNodeStatus::Deployed,
        state: json!([]),
        last_job_id: None,
        last_error: None,
        updated_at: now,
        images: None,
    };
    store.put_node(&part).await.unwrap();

    // What deploying and adopting them leaves behind: `running`, as of then.
    let mut ids = BTreeMap::new();
    let of_stack = |name: &str| json!({ "stack": "shop", "stack_id": stack, "service": name });

    for (name, runtime, adopted, spec) in [
        ("api", "container", Value::Null, json!({ "environment": "prod", "image": "ghcr.io/example/api:1" })),
        ("db", "container", json!("old-db"), json!({ "image": "postgres:17" })),
        ("web", "compose-service", Value::Null, of_stack("web")),
        ("worker", "compose-service", Value::Null, of_stack("worker")),
        ("migrate", "compose-service", Value::Null, of_stack("migrate")),
    ] {
        let id = ServiceId::new();
        let service: Service = serde_json::from_value(json!({
            "id": id, "workspace_id": h.default_org, "environment_id": env["id"], "name": name, "runtime": runtime,
            "spec": spec, "env": [], "adopted_from": adopted,
            "created_by": { "type": "user", "id": forge_core::UserId::new() }, "created_at": 0, "updated_at": 0,
        }))
        .unwrap();
        let instance: ServiceInstance = serde_json::from_value(json!({
            "service_id": id, "server_id": server, "role": "active", "status": "deployed", "state": "running",
            "last_job_id": null, "last_error": null, "updated_at": 0,
        }))
        .unwrap();
        store.put_service(&service).await.unwrap();
        store.put_instance(&instance).await.unwrap();
        ids.insert(name, id.to_string());
    }

    let nginx = Installation {
        id: InstallationId::new(),
        workspace_id: h.default_org.parse().unwrap(),
        server_id: server,
        package: "nginx".into(),
        version: "1.28".into(),
        params: BTreeMap::new(),
        status: InstallationStatus::Installed,
        state: Some("running".into()),
        observed_at: Some(Timestamp(0)),
        env: BTreeMap::new(),
        last_job_id: None,
        last_error: None,
        versions: None,
        update_policy: forge_core::model::UpdatePolicy::Notify,
        created_at: Timestamp(0),
        updated_at: Timestamp(0),
    };
    store.put_installation(&nginx).await.unwrap();
    let up = ["prod-shop-web-1", "prod-shop-web-2", "prod-shop-worker-1", "forge-app-prod-api", "old-db"];
    let mut containers = BTreeMap::from(up.map(|c| (c, "running")));
    containers.insert("prod-shop-migrate-1", "exited");

    Node { h, server, ids, nginx: nginx.id, containers, nginx_state: "running" }
}

#[tokio::test]
async fn rules_see_every_kind_of_service_stop_and_start() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let mut node = set_up(&h, &admin).await;

    // Before a report, the states of the last job prove nothing: the rule is
    // saved and says what it does not see.
    let (stopped, seen) = create_rule(&admin, "services", STATE, "exited", "running").await;
    assert_eq!((seen["reporting"].as_u64(), seen["total"].as_u64()), (Some(0), Some(5)), "{seen}");
    assert!(seen["warning"].as_str().unwrap().starts_with("0 of 5 services"), "{seen}");
    assert_eq!(seen["missing"].as_array().unwrap().len(), 5);
    let (not_live, _) = create_rule(&admin, "services", LIVE, "failing", "passing").await;
    let (package, _) = create_rule(&admin, "installations", "package.state", "stopped", "running").await;

    let (s, health) = admin.get(&format!("/api/v1/services/{}/health", node.ids["web"])).await;
    assert_eq!((s, health["can_configure"].as_bool()), (StatusCode::OK, Some(false)), "{health}");
    assert!(health["instances"][0]["checks"][0]["received_at"].is_null(), "no data yet: {health}");

    // One report later every service has data.
    node.report().await;
    expect_covered(&admin, &stopped, 5).await;
    expect_covered(&admin, &not_live, 5).await;
    expect_covered(&admin, &package, 1).await;
    let (_, health) = admin.get(&format!("/api/v1/services/{}/health", node.ids["web"])).await;
    assert_eq!(health["instances"][0]["status"], "healthy", "{health}");
    assert_eq!(listed(&admin, &node.ids["db"]).await, "running");
    assert_eq!(listed(&admin, &node.ids["migrate"]).await, "completed", "a finished task is not down");

    // Stopped outside Forge: both rules fire for that service alone. One of
    // two copies of `web` counts. A compose container that is gone counts.
    for (service, container, state) in [
        ("api", "forge-app-prod-api", Some("exited")),
        ("db", "old-db", Some("exited")),
        ("web", "prod-shop-web-2", Some("exited")),
        ("worker", "prod-shop-worker-1", None),
    ] {
        match state {
            Some(s) => node.containers.insert(container, s),
            None => node.containers.remove(container),
        };

        node.report().await;
        let id = node.ids[service].clone();
        expect_alarms(&admin, service, &[(STATE, &id), (LIVE, &id)]).await;
        assert_ne!(listed(&admin, &id).await, "running", "{service}");

        node.containers.insert(container, "running");
        node.report().await;
        expect_alarms(&admin, "started again", &[]).await;
        assert_eq!(listed(&admin, &id).await, "running", "{service}");
    }

    // A node speaks only for its own packages.
    let elsewhere = [(node.nginx, "stopped".to_owned())];
    let store = &h.app.state.store;
    store.observe_installations(ServerId::new(), &elsewhere, h.app.state.clock.now()).await.unwrap();
    assert_eq!(store.get_installation(node.nginx).await.unwrap().unwrap().state.as_deref(), Some("running"));

    // A package's service stopped outside Forge, without a package job.
    node.nginx_state = "stopped";
    node.report().await;
    let nginx = node.nginx.to_string();
    expect_alarms(&admin, "nginx", &[("package.state", &nginx)]).await;
    node.nginx_state = "running";
    node.report().await;
    expect_alarms(&admin, "nginx again", &[]).await;

    // The node goes away. Marking its services stranded is no news of their
    // state: they stay as old as the last report (D-353).
    let id: ServiceId = node.ids["db"].parse().unwrap();
    let seen = store.list_instances(id).await.unwrap().remove(0).observed_at;
    store.put_setting(forge_server::reconcile::GRACE_KEY, "0", Timestamp(1)).await.unwrap();
    store.set_status(node.server, forge_core::model::AgentStatus::Offline).await.unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(30);

    loop {
        h.app.state.reconciler.tick().await.unwrap();
        let i = store.list_instances(id).await.unwrap().remove(0);

        if i.status == forge_core::model::InstanceStatus::Stranded {
            assert!(seen.is_some());
            assert_eq!(i.observed_at, seen);

            break;
        }

        assert!(std::time::Instant::now() < end, "{i:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    h.app.stop().await;
}
