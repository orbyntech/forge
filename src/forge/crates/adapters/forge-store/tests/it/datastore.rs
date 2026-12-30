//! The main data store: its figures, and what clearing takes and leaves.

use forge_core::Timestamp;
use forge_core::datastore::{DEPLOYMENTS_KEPT, DataStore, PRIVILEGED_APPROVAL_PREFIX, StoreEngine, StoreHistory};
use forge_store::Store;
use sqlx::Row;

const OLD: i64 = 1_000;
const NEW: i64 = 9_000;
const BEFORE: Timestamp = Timestamp(5_000);

async fn open() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();

    (dir, store)
}

/// Runs statements without the foreign keys, so a test seeds only the rows
/// it is about.
async fn seed(store: &Store, sql: &[String]) {
    let mut c = store.pool().acquire().await.unwrap();
    sqlx::query("PRAGMA foreign_keys = OFF").execute(&mut *c).await.unwrap();

    for s in sql {
        sqlx::query(s).execute(&mut *c).await.unwrap_or_else(|e| panic!("{s}: {e}"));
    }

    sqlx::query("PRAGMA foreign_keys = ON").execute(&mut *c).await.unwrap();
}

async fn ids(store: &Store, sql: &str) -> Vec<String> {
    let rows = sqlx::query(sql).fetch_all(store.pool()).await.unwrap();

    rows.iter().map(|r| r.get::<String, _>(0)).collect()
}

fn job(id: &str, status: &str, at: i64) -> [String; 2] {
    [
        format!(
            "INSERT INTO jobs (id, kind, resource, principal, payload, state, status, max_attempts, next_run_at,
                               created_at, updated_at)
             VALUES ('{id}', 'k', 'r', 'p', '{{}}', '{{}}', '{status}', 1, 0, {at}, {at})"
        ),
        format!(
            "INSERT INTO job_steps (job_id, step_index, name, status, started_at) VALUES ('{id}', 0, 's', 'done', {at})"
        ),
    ]
}

fn deployment(id: &str, state: &str, at: i64, finished: Option<i64>, job: &str) -> [String; 2] {
    let finished = finished.map_or("NULL".into(), |f| f.to_string());

    [
        format!(
            "INSERT INTO deployments (id, service_id, workspace_id, release_id, release_number, from_release, kind,
                                      strategy, state, job_id, plan, step, created_by, created_at, updated_at, finished_at)
             VALUES ('{id}', 'svc', 'w', 'r', 1, 0, 'deploy', 'rolling', '{state}', '{job}', '{{}}', 0, 'u', {at}, {at},
                     {finished})"
        ),
        format!("INSERT INTO deployment_events (deployment_id, seq, at, level, message) VALUES ('{id}', 1, {at}, 'info', 'm')"),
    ]
}

#[tokio::test]
async fn jobs_something_refers_to_stay() {
    let (_dir, store) = open().await;
    let mut sql = Vec::new();

    for (id, status, at) in [
        ("old", "succeeded", OLD),
        ("old-failed", "failed", OLD),
        ("new", "succeeded", NEW),
        ("running", "running", OLD),
        ("queued", "queued", OLD),
        ("last-of-instance", "succeeded", OLD),
        ("last-of-stack", "succeeded", OLD),
        ("of-deployment", "succeeded", OLD),
        ("approved-by", "succeeded", OLD),
    ] {
        sql.extend(job(id, status, at));
    }

    sql.extend(deployment("d", "succeeded", OLD, Some(OLD), "of-deployment"));
    sql.push(
        "INSERT INTO service_instances (service_id, server_id, role, status, state, last_job_id, updated_at)
         VALUES ('svc', 'n', 'primary', 'running', '{}', 'last-of-instance', 1)"
            .into(),
    );
    sql.push(
        "INSERT INTO stack_nodes (stack_id, server_id, services, selected, revision, status, state, last_job_id, updated_at)
         VALUES ('st', 'n', '[]', '[]', 1, 'running', '{}', 'last-of-stack', 1)"
            .into(),
    );
    sql.push(format!(
        "INSERT INTO settings (key, value, updated_at)
         VALUES ('{PRIVILEGED_APPROVAL_PREFIX}svc.n', '{{\"job\":\"approved-by\"}}', 1), ('other', 'old-failed', 1)"
    ));

    // One run whose only job goes, one that keeps a job.
    for (run, job) in [("run-gone", "old"), ("run-kept", "new")] {
        sql.push(format!(
            "INSERT INTO deploy_runs (id, workspace_id, source, created_by, created_at) VALUES ('{run}', 'w', 'deploy', 'u', {OLD})"
        ));
        sql.push(format!("INSERT INTO deploy_run_jobs (run_id, seq, job_id) VALUES ('{run}', 1, '{job}')"));
    }

    seed(&store, &sql).await;

    assert_eq!(store.count_history(StoreHistory::Jobs, BEFORE).await.unwrap(), 2);
    assert_eq!(store.clear_history(StoreHistory::Jobs, BEFORE, 1).await.unwrap(), 1, "no more than asked for");
    assert_eq!(store.clear_history(StoreHistory::Jobs, BEFORE, 500).await.unwrap(), 1);
    assert_eq!(store.clear_history(StoreHistory::Jobs, BEFORE, 500).await.unwrap(), 0);

    let kept = ["approved-by", "last-of-instance", "last-of-stack", "new", "of-deployment", "queued", "running"];
    assert_eq!(ids(&store, "SELECT id FROM jobs ORDER BY id").await, kept);
    assert_eq!(ids(&store, "SELECT job_id FROM job_steps ORDER BY job_id").await, kept);
    assert_eq!(ids(&store, "SELECT id FROM deploy_runs").await, ["run-kept"]);
}

#[tokio::test]
async fn the_newest_deployments_and_the_current_release_stay() {
    let (_dir, store) = open().await;
    let mut sql = Vec::new();

    // The oldest succeeded, the one before the newest ten waits for an
    // approval, and every later one failed.
    sql.extend(deployment("a-older", "succeeded", 1, Some(1), "j"));
    sql.extend(deployment("b-current", "succeeded", 2, Some(2), "j"));
    sql.extend(deployment("c-failed", "failed", 3, Some(3), "j"));
    sql.extend(deployment("d-waiting", "awaiting_approval", 4, None, "j"));

    for i in 0..i64::from(DEPLOYMENTS_KEPT) {
        sql.extend(deployment(&format!("e-{i:02}"), "failed", 10 + i, Some(10 + i), "j"));
    }

    seed(&store, &sql).await;

    assert_eq!(store.count_history(StoreHistory::Deployments, BEFORE).await.unwrap(), 2);
    assert_eq!(store.clear_history(StoreHistory::Deployments, BEFORE, 500).await.unwrap(), 2);

    let left = ids(&store, "SELECT id FROM deployments ORDER BY id").await;
    assert_eq!(left.len(), 2 + DEPLOYMENTS_KEPT as usize);
    assert_eq!(left[..2], ["b-current", "d-waiting"]);
    assert_eq!(ids(&store, "SELECT deployment_id FROM deployment_events ORDER BY deployment_id").await, left);
}

#[tokio::test]
async fn alarms_with_a_message_to_send_stay() {
    let (_dir, store) = open().await;
    let mut sql = Vec::new();

    for (id, state, resolved) in [
        ("over", "resolved", "1000"),
        ("ended", "ended", "1000"),
        ("recent", "resolved", "9000"),
        ("firing", "firing", "NULL"),
        ("unplanned", "resolved", "1000"),
        ("sending", "resolved", "1000"),
        ("silenced", "resolved", "1000"),
    ] {
        sql.push(format!(
            "INSERT INTO alarms (id, workspace_id, rule_id, rule_revision, title, severity, fingerprint, resource_kind,
                                 resource_id, subject, state, fired_value, fired_at, resolved_at)
             VALUES ('{id}', 'w', 'r', 1, 't', 'major', '{id}', 'server', 'n', 's', '{state}', '{{}}', 1, {resolved})"
        ));
        sql.push(format!("INSERT INTO alarm_events (alarm_id, at, kind, detail) VALUES ('{id}', 1, 'fired', '')"));
        let planned = if id == "unplanned" { "NULL" } else { "1" };
        sql.push(format!(
            "INSERT INTO alarm_transitions (alarm_id, kind, workspace_id, at, planned_at)
             VALUES ('{id}', 'resolved', 'w', 1, {planned})"
        ));
    }

    for (alarm, status) in [("over", "sent"), ("sending", "pending"), ("silenced", "suppressed")] {
        sql.push(format!(
            "INSERT INTO notification_deliveries (id, workspace_id, alarm_id, event, occurrence, channel_id, dedupe_key,
                 status, attempts, next_attempt_at, created_at, channel_name, policy_name, alarm_title)
             VALUES ('m-{alarm}', 'w', '{alarm}', 'resolved', 0, 'c', '{alarm}', '{status}', 1, 0, 1, 'c', 'p', 't')"
        ));
        sql.push(format!(
            "INSERT INTO notification_attempts (delivery_id, number, at, ok, duration_ms) VALUES ('m-{alarm}', 1, 1, 1, 1)"
        ));
    }

    seed(&store, &sql).await;

    assert_eq!(store.count_history(StoreHistory::Alarms, BEFORE).await.unwrap(), 2);
    assert_eq!(store.clear_history(StoreHistory::Alarms, BEFORE, 500).await.unwrap(), 2);
    let kept = ["firing", "recent", "sending", "silenced", "unplanned"];
    assert_eq!(ids(&store, "SELECT id FROM alarms ORDER BY id").await, kept);
    assert_eq!(ids(&store, "SELECT alarm_id FROM alarm_events ORDER BY alarm_id").await, kept);
    assert_eq!(ids(&store, "SELECT alarm_id FROM alarm_transitions ORDER BY alarm_id").await, kept);

    assert_eq!(store.count_history(StoreHistory::Notifications, BEFORE).await.unwrap(), 1);
    assert_eq!(store.clear_history(StoreHistory::Notifications, BEFORE, 500).await.unwrap(), 1);
    let kept = ["m-sending", "m-silenced"];
    assert_eq!(ids(&store, "SELECT id FROM notification_deliveries ORDER BY id").await, kept);
    assert_eq!(ids(&store, "SELECT delivery_id FROM notification_attempts ORDER BY delivery_id").await, kept);
}

#[tokio::test]
async fn live_events_and_health_history_go_by_age() {
    let (_dir, store) = open().await;
    let mut sql = Vec::new();

    for at in [OLD, NEW] {
        sql.push(format!(
            "INSERT INTO activity (id, at, background, body, visible_to) VALUES ('a{at}', {at}, 0, '{{}}', '[]')"
        ));
        sql.push(format!(
            "INSERT INTO observation_history (resource_type, resource_id, server_id, subject, generation, observed_at,
                                              value, source, received_at, fresh_until, skewed)
             VALUES ('server', 'n', 'n', 's{at}', '1', {at}, '1', 'agent', {at}, 0, 0)"
        ));
    }

    seed(&store, &sql).await;

    for what in [StoreHistory::Activity, StoreHistory::HealthHistory] {
        assert_eq!(store.count_history(what, BEFORE).await.unwrap(), 1, "{what:?}");
        assert_eq!(store.clear_history(what, BEFORE, 500).await.unwrap(), 1, "{what:?}");
        assert_eq!(store.count_history(what, BEFORE).await.unwrap(), 0, "{what:?}");
    }

    assert_eq!(ids(&store, "SELECT id FROM activity").await, ["a9000"]);
    assert_eq!(ids(&store, "SELECT subject FROM observation_history").await, ["s9000"]);
}

#[tokio::test]
async fn compacting_gives_the_room_of_deleted_data_back() {
    let (_dir, store) = open().await;
    let body = "x".repeat(4000);
    let sql: Vec<String> = (0..500)
        .map(|i| {
            format!(
                "INSERT INTO activity (id, at, background, body, visible_to) VALUES ('{i}', {OLD}, 0, '{body}', '[]')"
            )
        })
        .collect();
    seed(&store, &sql).await;

    let full = store.facts().await.unwrap();
    let activity = full.tables.iter().find(|t| t.name == "activity").unwrap();
    assert_eq!((full.engine, activity.rows), (StoreEngine::Sqlite, 500));
    assert!(activity.bytes > 500 * 4000, "{activity:?}");
    assert!(full.tables.iter().map(|t| t.bytes).sum::<u64>() <= full.size_bytes, "indexes are counted once");
    assert!(full.wal_bytes.is_some() && !full.version.is_empty(), "{full:?}");

    store.clear_history(StoreHistory::Activity, BEFORE, 500).await.unwrap();
    let cleared = store.facts().await.unwrap();
    assert_eq!(cleared.size_bytes, full.size_bytes, "SQLite keeps the room for new data");
    assert!(cleared.free_bytes.unwrap() > 500 * 4000, "{:?}", cleared.free_bytes);

    store.compact().await.unwrap();
    let compact = store.facts().await.unwrap();
    assert_eq!(compact.free_bytes, Some(0));
    assert!(compact.size_bytes < full.size_bytes - 500 * 4000);
}
