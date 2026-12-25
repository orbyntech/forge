//! `GET /jobs`: who sees which jobs, paging over rows the caller may not
//! see, and what a job answer leaves out. The ignored test at the end
//! measures the time and the queries of a long list.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use forge_core::model::{AgentStatus, Environment, Job, JobStatus, NewJob, NodeRole, Server, Service, ServiceRuntime};
use forge_core::ports::{JobRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::*;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// One day ahead of the clock: jobs queued for then are never picked up by
/// the running engine, so they stay as the test wrote them.
fn later(h: &Harness, n: i64) -> Timestamp {
    Timestamp(h.app.state.clock.now().0 + 86_400_000 + n)
}

fn server(ws: WorkspaceId, name: &str) -> Server {
    Server {
        id: ServerId::new(),
        workspace_id: ws,
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: name.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Offline,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(1),
    }
}

fn service(ws: WorkspaceId, environment: EnvironmentId, name: &str) -> Service {
    Service {
        id: ServiceId::new(),
        workspace_id: ws,
        environment_id: environment,
        name: name.into(),
        runtime: ServiceRuntime::from_name("service"),
        spec: json!({ "command": "true" }),
        env: vec![],
        created_by: Principal::User(UserId::new()),
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
        version: 0,
        source: String::new(),
        secrets_changed_at: None,
        adopted_from: None,
        adopted_id: None,
    }
}

async fn environment(h: &Harness, name: &str) -> Environment {
    let e = Environment {
        id: EnvironmentId::new(),
        workspace_id: h.default_org.parse().unwrap(),
        cluster_id: None,
        project_id: None,
        name: name.into(),
        protected: false,
        created_at: Timestamp(1),
    };
    h.app.state.store.create_environment(&e).await.unwrap();

    e
}

async fn put_job(h: &Harness, kind: &str, resource: EntityRef, payload: Value, n: i64) -> Job {
    let job = NewJob {
        kind: kind.into(),
        // The stored workspace must never make a job visible by itself.
        workspace_id: Some(h.default_org.parse().unwrap()),
        resource,
        principal: Principal::User(UserId::new()),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload,
        max_attempts: 1,
    };

    h.app.state.store.insert_job(job, later(h, n)).await.unwrap().0
}

fn ids(list: &Value) -> Vec<String> {
    list.as_array().unwrap().iter().map(|j| j["id"].as_str().unwrap().to_owned()).collect()
}

/// Every page of `GET /jobs` with `limit` rows, following the cursor.
async fn all_pages(c: &Client, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut before = String::new();

    loop {
        let (s, page) = c.get(&format!("/api/v1/jobs?limit={limit}&before={before}")).await;
        assert_eq!(s, StatusCode::OK, "{page}");
        out.extend(ids(&page));

        let rows = page.as_array().unwrap();

        if rows.len() < limit {
            return out;
        }

        let last = &rows[limit - 1];
        before = format!("{}:{}", last["created_at"], last["id"].as_str().unwrap());
    }
}

#[tokio::test]
async fn a_list_shows_only_visible_jobs_and_pages_over_the_rest() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws: WorkspaceId = h.default_org.parse().unwrap();
    let env = environment(&h, "prod").await;
    let (mine, theirs) = (service(ws, env.id, "mine"), service(ws, env.id, "theirs"));

    for s in [&mine, &theirs] {
        h.app.state.store.put_service(s).await.unwrap();
    }

    let on = |id: ServiceId| EntityRef::new(EntityKind::Service, id);
    let targets = [on(mine.id), on(theirs.id), on(theirs.id), on(ServiceId::new())];
    let mut visible = Vec::new();
    let mut existing = Vec::new();
    let mut orphan = None;

    for n in 0..240_i64 {
        let which = usize::try_from(n).unwrap() % targets.len();
        let job = put_job(&h, "test.kind", targets[which].clone(), json!({}), n).await;

        match which {
            0 => visible.push(job.id.to_string()),
            3 => orphan = Some(job.id),
            _ => {}
        }

        if which != 3 {
            existing.push(job.id.to_string());
        }
    }

    // Newest first.
    visible.reverse();
    existing.reverse();
    let dev = user_with_role(&h, &admin, "dev@example.com", "developer", &format!("service:{}", mine.id)).await;

    // Pages of every size give each visible job once, in order.
    for limit in [7, 60, 500] {
        assert_eq!(all_pages(&dev, limit).await, visible, "limit {limit}");
        assert_eq!(all_pages(&admin, limit).await, existing, "limit {limit}: a job without its service stays hidden");
    }

    let (s, _) = admin.get(&format!("/api/v1/jobs/{}", orphan.unwrap())).await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN, "{s}");
}

/// Finishes `job` with `output` in its state, as an earlier version left it.
async fn finish_with(h: &Harness, job: &Job, output: Value) {
    let store = &h.app.state.store;
    let (now, lease) = (later(h, 3_600_000), later(h, 7_200_000));
    let claimed = store.claim_job("test", now, lease).await.unwrap().unwrap();
    assert_eq!(claimed.id, job.id);
    let state = json!({ "operation_id": "op-1", "output": output });
    store.complete_step(job.id, claimed.lease_token, 0, &state, now).await.unwrap();
    store.finish_job(job.id, claimed.lease_token, JobStatus::Succeeded, None, now).await.unwrap();
}

/// The output of a read-only container operation is only in the answer of
/// the call: jobs stored with one are returned without it.
#[tokio::test]
async fn a_container_read_job_is_returned_without_its_output() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws: WorkspaceId = h.default_org.parse().unwrap();
    let node = server(ws, "lab-a");
    h.app.state.store.create_server(&node).await.unwrap();
    let commands = [
        (json!({ "type": "container", "op": "logs", "id": "web" }), false),
        (json!({ "type": "container", "op": "inspect", "id": "web" }), false),
        (json!({ "type": "container", "op": "inspect", "id": "web", "reveal_env": true }), false),
        (json!({ "type": "container", "op": "restart", "id": "web" }), true),
        (json!({ "type": "ping" }), true),
    ];

    for (n, (command, kept)) in (0_i64..).zip(commands) {
        let payload = json!({ "server_id": node.id, "command": command });
        let job = put_job(&h, "agent.command", EntityRef::server(node.id), payload, n).await;
        finish_with(&h, &job, json!("the output")).await;

        let (s, one) = admin.get(&format!("/api/v1/jobs/{}", job.id)).await;
        assert_eq!(s, StatusCode::OK, "{one}");
        let (_, list) = admin.get("/api/v1/jobs").await;
        let listed = list.as_array().unwrap().iter().find(|j| j["id"] == one["id"]).unwrap();
        let (_, live) = admin.get(&format!("/api/v1/jobs/{}/live", job.id)).await;

        for j in [&one, listed] {
            assert_eq!(j["state"].get("output").is_some(), kept, "{command}: {j}");
            assert_eq!(j["state"]["operation_id"], "op-1", "the rest of the state stays");
        }

        assert_eq!(live, json!({ "output": null, "status": "succeeded" }));
    }
}

/// Counts the statements sqlx runs, from its log events.
struct QueryCounter;

static QUERIES: AtomicU64 = AtomicU64::new(0);

impl tracing::Subscriber for QueryCounter {
    fn enabled(&self, m: &tracing::Metadata<'_>) -> bool {
        m.target() == "sqlx::query"
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, _: &tracing::Event<'_>) {
        QUERIES.fetch_add(1, Ordering::Relaxed);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

async fn measure(c: &Client, what: &str, path: &str) {
    let mut times = Vec::new();
    let mut queries = Vec::new();
    let mut rows = 0;

    for _ in 0..7 {
        let before = QUERIES.load(Ordering::Relaxed);
        let t = Instant::now();
        let (s, list) = c.get(path).await;
        times.push(t.elapsed().as_secs_f64() * 1e3);
        queries.push(QUERIES.load(Ordering::Relaxed) - before);
        assert_eq!(s, StatusCode::OK, "{list}");
        rows = list.as_array().unwrap().len();
    }

    times.sort_by(f64::total_cmp);
    queries.sort_unstable();
    println!("{what}: {rows} rows, median {:.0} ms, median {} queries", times[3], queries[3]);
}

/// Prints the time and the number of queries of `GET /jobs` over 1,000
/// jobs on 10 nodes and 20 services. Run it alone:
/// `cargo test -p forge-server --test it jobs_list::measure -- --ignored --nocapture`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement: run explicitly with --ignored --nocapture"]
async fn measure_long_job_lists() {
    tracing::subscriber::set_global_default(QueryCounter).unwrap();
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws: WorkspaceId = h.default_org.parse().unwrap();
    let env = environment(&h, "prod").await;
    let store = &h.app.state.store;
    let mut targets = Vec::new();

    for i in 0..10 {
        let s = server(ws, &format!("lab-{i}"));
        store.create_server(&s).await.unwrap();
        targets.push(EntityRef::server(s.id));
    }

    for i in 0..20 {
        let s = service(ws, env.id, &format!("app-{i}"));
        store.put_service(&s).await.unwrap();
        targets.push(EntityRef::new(EntityKind::Service, s.id));
    }

    let payload = json!({ "command": { "type": "ping" }, "note": "x".repeat(500) });

    for n in 0..1_000_i64 {
        let target = targets[usize::try_from(n).unwrap() % targets.len()].clone();
        put_job(&h, "test.kind", target, payload.clone(), n).await;
    }

    measure(&admin, "limit=100, all visible", "/api/v1/jobs?limit=100").await;
    measure(&admin, "limit=500, all visible", "/api/v1/jobs?limit=500").await;

    let gone = EntityRef::new(EntityKind::Service, ServiceId::new());
    put_job(&h, "test.kind", gone, payload, 2_000).await;
    measure(&admin, "limit=100, one hidden", "/api/v1/jobs?limit=100").await;
    measure(&admin, "limit=500, one hidden", "/api/v1/jobs?limit=500").await;
}
