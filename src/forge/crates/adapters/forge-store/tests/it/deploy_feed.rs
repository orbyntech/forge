//! The deployments feed: filters by project, environment and service, the
//! creation-time cursor, and counts per bucket and state.

use forge_core::deploy::DeploymentState;
use forge_core::deploy_feed::{DeploymentFeed, FeedFilter, fill};
use forge_core::time_buckets::{BucketWidth, TimeWindow};
use forge_core::*;
use forge_store::Store;

const HOUR: i64 = 3_600_000;

struct Seed {
    store: Store,
    ws: WorkspaceId,
    project: ProjectId,
    prod: EnvironmentId,
    web: ServiceId,
    api: ServiceId,
    gone: ServiceId,
    _dir: tempfile::TempDir,
}

/// Runs on one connection: `PRAGMA foreign_keys` holds per connection, not per pool.
async fn exec(c: &mut sqlx::AnyConnection, sql: &str) {
    sqlx::query(sql).execute(c).await.unwrap();
}

/// Two environments (prod in a project, dev in none), a service in each, and
/// deployments of a service that no longer exists. Rows are written directly:
/// the feed only reads them.
async fn seed() -> Seed {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let (ws, project, prod, dev) = (WorkspaceId::new(), ProjectId::new(), EnvironmentId::new(), EnvironmentId::new());
    let (web, api, gone) = (ServiceId::new(), ServiceId::new(), ServiceId::new());
    let user = UserId::new();
    let mut conn = store.pool().acquire().await.unwrap();
    exec(&mut conn, "PRAGMA foreign_keys = OFF").await;
    exec(&mut conn, &format!("INSERT INTO environments (id, workspace_id, scope_id, name, protected, created_at, project_id) VALUES ('{prod}', '{ws}', 'sc', 'prod', 0, 1, '{project}'), ('{dev}', '{ws}', 'sc', 'dev', 0, 1, NULL)")).await;
    exec(&mut conn, &format!("INSERT INTO services (id, workspace_id, environment_id, name, runtime, spec, env, created_by, created_at, updated_at) VALUES ('{web}', '{ws}', '{prod}', 'web', 'docker', '{{}}', '[]', 'user:{user}', 1, 1), ('{api}', '{ws}', '{dev}', 'api', 'docker', '{{}}', '[]', 'user:{user}', 1, 1)")).await;

    // web: hours 0..4, the third failed; api: hour 1 rolled back; gone: hour 2.
    let rows = [
        (web, 0, "succeeded"),
        (web, 1, "succeeded"),
        (web, 2, "failed"),
        (web, 3, "succeeded"),
        (api, 1, "rolled_back"),
        (gone, 2, "succeeded"),
    ];

    for (i, (svc, hour, state)) in rows.iter().enumerate() {
        let id = DeploymentId::new();
        let at = hour * HOUR + i64::try_from(i).unwrap();
        exec(&mut conn, &format!("INSERT INTO deployments (id, service_id, workspace_id, release_id, release_number, from_release, kind, strategy, state, plan, step, created_by, created_at, updated_at, finished_at) VALUES ('{id}', '{svc}', '{ws}', 'r', {n}, 0, 'apply', 'rolling', '{state}', '{{}}', 0, 'user:{user}', {at}, {at}, {at})", n = i + 1)).await;
    }

    // Another workspace's deployment never shows.
    exec(&mut conn, &format!("INSERT INTO deployments (id, service_id, workspace_id, release_id, release_number, from_release, kind, strategy, state, plan, step, created_by, created_at, updated_at) VALUES ('{}', '{web}', '{}', 'r', 1, 0, 'apply', 'rolling', 'failed', '{{}}', 0, 'user:{user}', 5, 5)", DeploymentId::new(), WorkspaceId::new())).await;
    exec(&mut conn, "PRAGMA foreign_keys = ON").await;
    drop(conn);

    Seed { store, ws, project, prod, web, api, gone, _dir: dir }
}

fn all(ws: WorkspaceId) -> FeedFilter {
    FeedFilter { workspace: ws, project: None, environment: None, service: None, since: None, before: None, limit: 100 }
}

#[tokio::test]
async fn the_feed_lists_a_workspaces_deployments_newest_first_with_their_place() {
    let s = seed().await;
    let rows = s.store.feed(&all(s.ws)).await.unwrap();
    assert_eq!(rows.len(), 6);
    assert!(rows.windows(2).all(|w| w[0].created_at > w[1].created_at));
    assert_eq!(rows[0].service_id, Some(s.web));
    assert_eq!(
        (rows[0].service_name.as_deref(), rows[0].environment_id, rows[0].project_id),
        (Some("web"), Some(s.prod), Some(s.project))
    );
    let api = rows.iter().find(|r| r.service_id == Some(s.api)).unwrap();
    assert_eq!((api.state, api.project_id), (DeploymentState::RolledBack, None));
    let gone = rows.iter().find(|r| r.service_id == Some(s.gone)).unwrap();
    assert_eq!((gone.service_name.as_deref(), gone.environment_id), (None, None));

    // Filters.
    let f = FeedFilter { project: Some(s.project), ..all(s.ws) };
    assert_eq!(s.store.feed(&f).await.unwrap().len(), 4);
    let f = FeedFilter { environment: Some(s.prod), service: Some(s.web), since: Some(Timestamp(HOUR)), ..all(s.ws) };
    assert_eq!(s.store.feed(&f).await.unwrap().len(), 3);

    // Pages by creation time.
    let first = s.store.feed(&FeedFilter { limit: 4, ..all(s.ws) }).await.unwrap();
    let rest = s.store.feed(&FeedFilter { before: Some(first[3].created_at), ..all(s.ws) }).await.unwrap();
    assert_eq!(first.len() + rest.len(), 6);
    assert!(rest.iter().all(|r| r.created_at < first[3].created_at));
}

#[tokio::test]
async fn feed_counts_group_by_bucket_and_state() {
    let s = seed().await;
    let w = TimeWindow::new(Some(Timestamp(0)), Timestamp(3 * HOUR + 10), BucketWidth::Hour);
    assert_eq!((w.from.0, w.count), (0, 4));
    let buckets = fill(&w, &s.store.feed_counts(&all(s.ws), &w).await.unwrap());
    let shape: Vec<(i64, i64, i64)> = buckets.iter().map(|b| (b.total, b.failed, b.rolled_back)).collect();
    assert_eq!(shape, [(1, 0, 0), (2, 0, 1), (2, 1, 0), (1, 0, 0)]);

    let prod = FeedFilter { environment: Some(s.prod), ..all(s.ws) };
    let buckets = fill(&w, &s.store.feed_counts(&prod, &w).await.unwrap());
    assert_eq!(buckets.iter().map(|b| b.total).sum::<i64>(), 4);
}

/// D-360: alert rules read how each service's last rollout ended.
#[tokio::test]
async fn the_newest_rollout_of_each_service_is_found() {
    use forge_core::alerts::NewestRollouts;

    let s = seed().await;
    let newest = || async {
        let mut all = s.store.newest_rollouts().await.unwrap();
        all.sort_by_key(|r| r.service != s.web);

        all.into_iter().map(|r| (r.service, r.state, r.replaced)).collect::<Vec<_>>()
    };
    let web = (s.web, DeploymentState::Succeeded, false);
    assert_eq!(newest().await, [web, (s.api, DeploymentState::RolledBack, false)], "not the deleted service's");

    // The rollback Forge started does not hide what failed.
    let insert = |id: &str, kind: &str, at: i64| {
        format!(
            "INSERT INTO deployments (id, service_id, workspace_id, release_id, release_number, from_release, kind, strategy, state, plan, step, created_by, created_at, updated_at, finished_at) VALUES ('{id}', '{}', '{}', 'r', 1, 0, '{kind}', 'rolling', 'succeeded', '{{}}', 0, 'user:x', {at}, {at}, {at})",
            s.api, s.ws
        )
    };
    let mut conn = s.store.pool().acquire().await.unwrap();
    exec(&mut conn, "PRAGMA foreign_keys = OFF").await;
    exec(&mut conn, &insert(&DeploymentId::new().to_string(), "auto_rollback", 2 * HOUR)).await;
    assert_eq!(newest().await[1], (s.api, DeploymentState::RolledBack, false));

    // A deploy in place after it does.
    exec(&mut conn, &format!("INSERT INTO deploy_runs (id, workspace_id, source, service_id, stack_id, created_by, created_at) VALUES ('{}', '{}', 'manual', '{}', NULL, 'user:x', {})", DeploymentId::new(), s.ws, s.api, 3 * HOUR)).await;
    assert_eq!(newest().await[1], (s.api, DeploymentState::RolledBack, true));

    // So does a rollback somebody asked for.
    exec(&mut conn, &insert(&DeploymentId::new().to_string(), "rollback", 4 * HOUR)).await;
    assert_eq!(newest().await[1], (s.api, DeploymentState::Succeeded, false));
}
