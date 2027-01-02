//! Adopting a running container as a service (D-180): the endpoint reads
//! the container without recreating it, needs a new agent and MFA, audits
//! the adoption, and the first deploy replaces the adopted container. The
//! upgrade path adopts the containers of removed object stores.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_core::ports::ServiceRepository;
use forge_core::tags::FactsRepository;
use forge_proto::messages::{CommandBody, CommandResult, command_body::Command};
use prost::Message;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::app_deploy::node;
use crate::common::*;

const SECRET: &str = "hunter2-root-secret";

/// Plays a node's agent: answers `inspect` with a RustFS container and
/// keeps every command it gets (`container:<op>` or the app spec).
struct Node {
    seen: Arc<Mutex<Vec<(String, Value)>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Node {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn inspected(name: &str) -> Value {
    json!({
        "id": "35dfaf1f3aba", "name": name, "image": "rustfs/rustfs:1.0.6",
        "state": { "Status": "running" }, "restart_policy": "unless-stopped",
        "ports": { "9000/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "19000" }],
                   "9001/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "19001" }] },
        "mounts": [{ "source": "/var/lib/docker/volumes/media-data/_data", "destination": "/data", "mode": "z" }],
        "networks": ["bridge"],
        "env": [
            { "key": "PATH", "value": "/usr/bin" },
            { "key": "RUSTFS_ACCESS_KEY", "value": "admin" },
            { "key": "RUSTFS_SECRET_KEY", "value": SECRET },
        ],
    })
}

async fn agent(h: &Harness, server: forge_core::ServerId, facts: Value) -> Node {
    h.app.state.store.put_facts(server, &facts, forge_core::Timestamp(1)).await.unwrap();
    let hub = h.app.state.hub.clone();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();

    let task = tokio::spawn(async move {
        let wake = hub.notifier(server);

        loop {
            for cmd in hub.take(server, 16) {
                let body = CommandBody::decode(cmd.body.as_slice()).unwrap();
                let out = match body.command {
                    Some(Command::ContainerAction(c)) => {
                        log.lock().unwrap().push((format!("container:{}", c.op), json!(c.id)));
                        if c.op == "inspect" { inspected(&c.id) } else { json!({}) }
                    }
                    Some(Command::ServiceStatus(u)) => {
                        log.lock().unwrap().push(("service_status".into(), json!(u.name)));
                        let state = if u.name == "postgresql.service" { "running" } else { "not_found" };
                        json!({ "name": u.name, "state": state })
                    }
                    Some(Command::AppAction(a)) => {
                        log.lock().unwrap().push((a.action.clone(), serde_json::from_str(&a.spec_json).unwrap()));
                        json!({ "state": "active", "logs": null })
                    }
                    _ => json!({}),
                };

                let result = CommandResult {
                    operation_id: body.operation_id,
                    ok: true,
                    output: out.to_string(),
                    ..Default::default()
                };
                hub.resolve(server, result);
            }

            wake.notified().await;
        }
    });

    Node { seen, task }
}

/// Waits up to a minute for `done`.
async fn until(what: &str, done: impl AsyncFn() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(60);

    while !done().await {
        assert!(std::time::Instant::now() < end, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn environment(admin: &Client, name: &str) -> Value {
    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": format!("{name}-cl") })).await;
    let (_, pr) = admin.post("/api/v1/projects", json!({ "name": format!("{name}-pr") })).await;
    let (s, ns) = admin
        .post("/api/v1/environments", json!({ "name": name, "cluster_id": cl["id"], "project_id": pr["id"] }))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{ns}");

    ns
}

async fn action(admin: &Client, id: &str, server: forge_core::ServerId, action: &str) -> Value {
    let (s, r) =
        admin.post(&format!("/api/v1/services/{id}/instances/{server}/actions"), json!({ "action": action })).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    wait_job(admin, r["job_id"].as_str().unwrap(), Duration::from_secs(60)).await
}

#[tokio::test]
async fn adoption_reads_the_container_without_recreating_it_and_the_first_deploy_replaces_it() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let server = node(&h, "lab-c").await;
    let ns = environment(&admin, "prod").await;
    let body = json!({ "environment_id": ns["id"], "server_id": server, "container": "rustfs-old" });

    // Reading environment values needs an MFA-verified session.
    let (s, _) = admin.post("/api/v1/services/adopt", body.clone()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    step_up(&mut admin).await;

    // An agent without the `adopted_containers` fact cannot keep it.
    let old = agent(&h, server, json!({ "container_options": true })).await;
    let (s, e) = admin.post("/api/v1/services/adopt", body.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::CONFLICT, Some("agent_update_required")), "{e}");
    drop(old);

    let fake = agent(&h, server, json!({ "adopted_containers": true, "container_options": true })).await;
    let (s, r) = admin
        .post(
            "/api/v1/services/adopt",
            json!({ "environment_id": ns["id"], "server_id": server, "container": "forge-app-prod-web" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "already a Forge service: {r}");

    let (s, r) = admin.post("/api/v1/services/adopt", body.clone()).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    let svc = &r["service"];
    assert_eq!((svc["name"].as_str(), svc["adopted_from"].as_str()), (Some("rustfs-old"), Some("rustfs-old")));
    assert_eq!(svc["spec"]["image"], "rustfs/rustfs:1.0.6");
    assert_eq!(svc["spec"]["ports"], json!(["19000:9000", "19001:9001"]));
    assert_eq!(svc["spec"]["volumes"], json!(["media-data:/data"]));
    assert_eq!(
        (r["instance"]["status"].as_str(), r["instance"]["state"].as_str()),
        (Some("deployed"), Some("running"))
    );
    assert!(!r.to_string().contains(SECRET), "{r}");

    // Only the inspect reached the node: nothing was recreated.
    let ops: Vec<String> = fake.seen.lock().unwrap().iter().map(|(k, _)| k.clone()).collect();
    assert_eq!(ops, ["container:inspect"]);

    // The same container twice is refused.
    let (s, _) = admin
        .post(
            "/api/v1/services/adopt",
            json!({ "environment_id": ns["id"], "server_id": server, "container": "rustfs-old", "name": "again" }),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);

    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    assert!(audit.to_string().contains("service.adopt"), "{audit}");
    assert!(!audit.to_string().contains(SECRET));

    // Until the first deploy, actions name the adopted container.
    let id = svc["id"].as_str().unwrap().to_owned();
    let done = action(&admin, &id, server, "status").await;
    assert_eq!(done["status"], "succeeded", "{done}");
    assert_eq!(fake.seen.lock().unwrap().last().unwrap().1["adopted_container"], "rustfs-old");

    // So does the shell the service page opens.
    let (_, now) = admin.get(&format!("/api/v1/services/{id}")).await;
    assert_eq!(now["shell_targets"], json!([{ "server_id": server, "container": "rustfs-old" }]), "{now}");

    // The first deploy tells the node to replace it, then forgets it.
    let done = action(&admin, &id, server, "deploy").await;
    assert_eq!(done["status"], "succeeded", "{done}");
    let (kind, spec) = fake.seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!((kind.as_str(), spec["adopted_container"].as_str()), ("deploy", Some("rustfs-old")));
    let secret = spec["env"].as_array().unwrap().iter().find(|e| e[0] == "RUSTFS_SECRET_KEY").cloned();
    assert_eq!(secret, Some(json!(["RUSTFS_SECRET_KEY", SECRET])), "the sealed value reaches the node");
    let (_, now) = admin.get(&format!("/api/v1/services/{id}")).await;
    assert!(now["adopted_from"].is_null(), "{now}");
    let name = format!("forge-app-{}-rustfs-old", ns["name"].as_str().unwrap());
    assert_eq!(now["shell_targets"], json!([{ "server_id": server, "container": name }]), "{now}");

    action(&admin, &id, server, "status").await;
    assert!(fake.seen.lock().unwrap().last().unwrap().1.get("adopted_container").is_none());
}

#[tokio::test]
async fn the_upgrade_adopts_the_containers_of_removed_object_stores() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = node(&h, "lab-c").await;
    let ns = environment(&admin, "storage").await;
    let (s, item) = admin
        .post(
            "/api/v1/vault/items",
            json!({ "name": "media (object store root)", "username": "admin", "password": SECRET }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{item}");
    let fake = agent(&h, server, json!({ "adopted_containers": true })).await;

    // What migration 0009 leaves behind for one store.
    sqlx::query(
        "INSERT INTO object_store_adoptions
            (id, workspace_id, environment_id, server_id, slug, settings, console_port, credential_id, created_by, created_at)
         SELECT $1, $2, $3, $4, 'media', NULL, 19001, $5, 'user:' || id, 1 FROM users WHERE email = $6",
    )
    .bind(format!("store-1:{server}"))
    .bind(&h.default_org)
    .bind(ns["id"].as_str().unwrap())
    .bind(server.to_string())
    .bind(item["id"].as_str().unwrap())
    .bind(ADMIN_EMAIL)
    .execute(h.app.state.store.pool())
    .await
    .unwrap();

    assert_eq!(h.app.state.store_upgrade.run_once().await.unwrap(), 0);
    let (_, list) = admin.get(&format!("/api/v1/services?environment_id={}", ns["id"].as_str().unwrap())).await;
    let svc = list.as_array().unwrap().iter().find(|s| s["name"] == "media").cloned().unwrap();
    assert_eq!(svc["adopted_from"], "forge-objstore-media");
    assert_eq!(svc["spec"]["console"]["port"], 19001);
    let ops: Vec<String> = fake.seen.lock().unwrap().iter().map(|(k, _)| k.clone()).collect();
    assert_eq!(ops, ["container:inspect"], "the container is not restarted");

    // The root credential stays a vault item, linked to the service.
    let (_, items) = admin.get("/api/v1/vault/items").await;
    let it = items.as_array().unwrap().iter().find(|i| i["id"] == item["id"]).cloned().unwrap();
    assert!(it["links"].to_string().contains(svc["id"].as_str().unwrap()), "{it}");

    // Nothing is left to do, and a second pass changes nothing.
    assert_eq!(h.app.state.store_upgrade.run_once().await.unwrap(), 0);
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    assert!(audit.to_string().contains("system:upgrade"), "{audit}");
}

/// D-186 (lab gap 6): an existing systemd unit, such as an App Store
/// package's, becomes a native service of a project. Forge reads its state
/// only, needs a new agent, never deploys over it, and acts on the unit.
#[tokio::test]
async fn an_existing_systemd_unit_is_adopted_and_never_deployed() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = node(&h, "lab-c").await;
    let ns = environment(&admin, "prod").await;
    let body = json!({ "environment_id": ns["id"], "server_id": server, "unit": "postgresql", "listen_port": 5432 });

    let (s, _) = admin
        .post(
            "/api/v1/services/adopt",
            json!({ "environment_id": ns["id"], "server_id": server, "unit": "a", "container": "b" }),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a container or a unit, not both");

    let old = agent(&h, server, json!({ "adopted_containers": true })).await;
    let (s, e) = admin.post("/api/v1/services/adopt", body.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::CONFLICT, Some("agent_update_required")), "{e}");
    drop(old);

    let fake = agent(&h, server, json!({ "adopted_units": true })).await;
    let forge_unit = json!({ "environment_id": ns["id"], "server_id": server, "unit": "forge-app-prod-web.service" });
    assert_eq!(admin.post("/api/v1/services/adopt", forge_unit).await.0, StatusCode::BAD_REQUEST);
    let missing = json!({ "environment_id": ns["id"], "server_id": server, "unit": "nope.service" });
    assert_eq!(admin.post("/api/v1/services/adopt", missing).await.0, StatusCode::CONFLICT);

    let (s, r) = admin.post("/api/v1/services/adopt", body).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    let svc = &r["service"];
    assert_eq!(
        (svc["name"].as_str(), svc["runtime"].as_str(), svc["adopted_from"].as_str()),
        (Some("postgresql"), Some("systemd"), Some("postgresql.service"))
    );
    assert_eq!(svc["spec"]["listen_port"], 5432);
    assert_eq!((r["instance"]["status"].as_str(), r["instance"]["state"].as_str()), (Some("deployed"), Some("active")));

    // Actions name the unit; a deploy is refused before it reaches the node.
    let id = svc["id"].as_str().unwrap().to_owned();
    let done = action(&admin, &id, server, "restart").await;
    assert_eq!(done["status"], "succeeded", "{done}");
    assert_eq!(fake.seen.lock().unwrap().last().unwrap().1["adopted_unit"], "postgresql.service");

    let (s, e) =
        admin.post(&format!("/api/v1/services/{id}/instances/{server}/actions"), json!({ "action": "deploy" })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(admin.post(&format!("/api/v1/services/{id}/deploy"), json!({})).await.0, StatusCode::CONFLICT);
    assert!(fake.seen.lock().unwrap().iter().all(|(k, _)| k != "deploy"));

    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    assert!(audit.to_string().contains("postgresql.service"), "the adoption is audited");
}

/// D-298: an adopted unit is never deployed, so its checks start with the
/// adoption (or, for one adopted before, when its agent lists the units it
/// checks without it), and its state follows what the agent reports. Stopped
/// by hand, it raises "Instance failed" and a liveness alert.
#[tokio::test]
async fn a_stopped_adopted_unit_raises_both_alerts() {
    use forge_proto::messages::{HealthReport, UnitState, UnitStates};

    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = node(&h, "lab-c").await;
    let ns = environment(&admin, "prod").await;
    let fake = agent(&h, server, json!({ "adopted_units": true })).await;
    let ingest = h.app.state.health_area.ingest.clone();
    let sent = |unit: &str| {
        let seen = fake.seen.lock().unwrap();
        seen.iter().any(|(k, v)| k == "health" && v["unit"] == unit)
    };

    let body = json!({ "environment_id": ns["id"], "server_id": server, "unit": "postgresql" });
    let (s, r) = admin.post("/api/v1/services/adopt", body).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    let id = r["service"]["id"].as_str().unwrap().to_owned();
    let environment = r["service"]["spec"]["environment"].as_str().unwrap().to_owned();
    until("the policy sent at adoption", async || sent("postgresql.service")).await;

    // Adopted by an older Forge, which sent nothing.
    let store = &h.app.state.store;
    let mut old: forge_core::model::Service = serde_json::from_value(r["service"].clone()).unwrap();
    let mut old_instance: forge_core::model::ServiceInstance = serde_json::from_value(r["instance"].clone()).unwrap();
    old.id = forge_core::ServiceId::new();
    old.name = "old".into();
    old.adopted_from = Some("old.service".into());
    old_instance.service_id = old.id;
    store.put_service(&old).await.unwrap();
    store.put_instance(&old_instance).await.unwrap();
    assert!(!sent("old.service"));
    ingest.observe_units(server, &UnitStates::default()).await;
    until("the backfilled policy", async || sent("old.service")).await;

    let rule = |name: &str, subject: &str, bad: &str, good: &str| {
        json!({
            "name": name, "severity": "critical", "scope": { "kind": "services", "ids": [id] }, "subject": subject,
            "spec": {
                "trigger": { "kind": "state_in", "states": [bad] },
                "mode": { "mode": "immediate" },
                "recovery": { "condition": { "kind": "state_in", "states": [good] }, "hold_ms": 0 },
            },
        })
    };

    for r in [
        rule("Instance failed", "app.instance.state", "failed", "active"),
        rule("Not live", "health.liveness.default", "failing", "passing"),
    ] {
        let (s, v) = admin.post("/api/v1/alert-rules", r).await;
        assert_eq!(s, StatusCode::CREATED, "{v}");
    }

    // `systemctl stop postgresql` on the node: what its agent then reports.
    let unit = UnitState {
        environment: environment.clone(),
        service: "postgresql".into(),
        unit: "postgresql.service".into(),
        state: "inactive".into(),
    };
    ingest.observe_units(server, &UnitStates { units: vec![unit] }).await;
    let (_, now) = admin.get(&format!("/api/v1/services/{id}")).await;
    assert_eq!(now["instances"][0]["state"], "inactive", "{now}");
    ingest.ingest(
        server,
        vec![HealthReport {
            environment,
            app: "postgresql".into(),
            purpose: "liveness".into(),
            check: "default".into(),
            state: "failing".into(),
            reason: "app_failure".into(),
            detail: "the systemd unit is inactive".into(),
            observed_at_ms: h.app.state.clock.now().0,
            fresh_for_ms: 600_000,
            ..HealthReport::default()
        }],
    );

    until("both alarms", async || {
        let (_, v) = admin.get("/api/v1/alarms?active=true").await;
        let v = v.to_string();
        v.contains("app.instance.state") && v.contains("health.liveness.default")
    })
    .await;
    h.app.stop().await;
}

/// D-187 (issue 5): a service that asks for it gets a managed ingest key in
/// its deploy environment; the key is reused, the setting never reaches the
/// node, and a revoked managed key is replaced on the next deploy.
#[tokio::test]
async fn an_injected_log_key_reaches_the_deploy_environment() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = node(&h, "lab-d").await;
    let ns = environment(&admin, "logs").await;
    let fake = agent(&h, server, json!({ "container_options": true })).await;
    let (s, svc) = admin
        .post(
            "/api/v1/services",
            json!({ "environment_id": ns["id"], "name": "api", "runtime": "systemd", "command": "python3 app.py",
                    "inject_log_key": true, "env": [{ "key": "MODE", "value": "prod" }] }),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{svc}");
    assert_eq!(svc["spec"]["inject_log_key"], true);
    let id = svc["id"].as_str().unwrap().to_owned();
    let (s, r) = admin.put(&format!("/api/v1/services/{id}/instances"), json!([{ "server_id": server }])).await;
    assert_eq!(s, StatusCode::OK, "{r}");

    let deployed_env = |fake: &Node| {
        let (kind, spec) = fake.seen.lock().unwrap().iter().rev().find(|(k, _)| k == "deploy").cloned().unwrap();
        assert_eq!(kind, "deploy");
        assert!(spec.get("inject_log_key").is_none(), "the setting stays on the server: {spec}");
        let get = |k: &str| {
            spec["env"].as_array().unwrap().iter().find(|e| e[0] == k).and_then(|e| e[1].as_str()).map(str::to_owned)
        };

        (get("FORGE_LOG_KEY").unwrap(), get("OTEL_EXPORTER_OTLP_HEADERS").unwrap())
    };

    let done = action(&admin, &id, server, "deploy").await;
    assert_eq!(done["status"], "succeeded", "{done}");
    let (key, headers) = deployed_env(&fake);
    assert!(key.starts_with("flk_"), "{key}");
    assert_eq!(headers, format!("Authorization=Bearer%20{key}"));

    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    assert!(audit.to_string().contains("service.log_key.create"), "making the key is audited");
    assert!(!audit.to_string().contains(&key), "never the token");

    // The managed key is listed as such, and the next deploy reuses it.
    let (_, keys) = admin.get(&format!("/api/v1/services/{id}/log-keys")).await;
    let managed: Vec<&Value> = keys.as_array().unwrap().iter().filter(|k| k["managed"] == true).collect();
    assert_eq!(managed.len(), 1, "{keys}");
    action(&admin, &id, server, "deploy").await;
    assert_eq!(deployed_env(&fake).0, key, "reused");

    // Revoking it rotates: the next deploy brings a new key.
    let key_id = managed[0]["id"].as_str().unwrap();
    let revoke = admin.call(reqwest::Method::DELETE, &format!("/api/v1/log-keys/{key_id}"), None).await;
    assert_eq!(revoke.0, StatusCode::NO_CONTENT);
    action(&admin, &id, server, "deploy").await;
    assert_ne!(deployed_env(&fake).0, key, "a new key after the old one was revoked");
}

/// Issue 5: a service lists log files; bad patterns are refused, and a
/// deploy needs an agent that reports `log_files`.
#[tokio::test]
async fn log_files_are_checked_and_need_a_new_agent() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let server = node(&h, "lab-e").await;
    let ns = environment(&admin, "files").await;
    let body = |files: Value| json!({ "environment_id": ns["id"], "name": "api", "runtime": "systemd", "command": "python3 app.py", "log_files": files });

    let (s, e) = admin.post("/api/v1/services", body(json!(["/srv/*/logs/app.log"]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a wildcard folder: {e}");
    let (s, e) = admin.post("/api/v1/services", body(json!(["../etc/shadow"]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let (s, svc) = admin.post("/api/v1/services", body(json!(["/srv/forge/apps/files/api/logs/*.log"]))).await;
    assert_eq!(s, StatusCode::CREATED, "{svc}");
    assert_eq!(svc["spec"]["log_files"], json!(["/srv/forge/apps/files/api/logs/*.log"]));
    let id = svc["id"].as_str().unwrap().to_owned();
    admin.put(&format!("/api/v1/services/{id}/instances"), json!([{ "server_id": server }])).await;

    let old = agent(&h, server, json!({ "container_options": true })).await;
    let done = action(&admin, &id, server, "deploy").await;
    assert_eq!(done["status"], "failed", "{done}");
    assert!(done["last_error"].as_str().unwrap_or_default().contains("too old to tail log files"), "{done}");
    drop(old);

    let fake = agent(&h, server, json!({ "log_files": true })).await;
    let done = action(&admin, &id, server, "deploy").await;
    assert_eq!(done["status"], "succeeded", "{done}");
    let spec = fake.seen.lock().unwrap().last().cloned().unwrap().1;
    assert_eq!(spec["log_files"], json!(["/srv/forge/apps/files/api/logs/*.log"]));
}
