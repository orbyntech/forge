//! The jobs list filters (kind, resource, principal, time) and its
//! creation-time cursor.

use forge_core::model::*;
use forge_core::ports::*;
use forge_core::*;
use forge_store::Store;
use serde_json::json;

fn job(kind: &str, resource: EntityRef, principal: &Principal) -> NewJob {
    NewJob {
        kind: kind.into(),
        workspace_id: None,
        resource,
        principal: principal.clone(),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({}),
        max_attempts: 3,
    }
}

#[tokio::test]
async fn jobs_filter_by_kind_resource_principal_and_time_and_page_by_creation() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let alice = Principal::User(UserId::new());
    let bob = Principal::User(UserId::new());
    let svc = EntityRef::new(EntityKind::Service, ServiceId::new());

    // Ten jobs, one per second: even ones are alice's on the service.
    for i in 0..10_i64 {
        let (kind, res, who) = if i % 2 == 0 {
            ("app.deploy", svc.clone(), &alice)
        } else {
            ("agent.command", EntityRef::platform(), &bob)
        };

        s.insert_job(job(kind, res, who), Timestamp(1_000 * (i + 1))).await.unwrap();
    }

    let ids = |jobs: &[Job]| jobs.iter().map(|j| j.created_at.0).collect::<Vec<_>>();
    let all = s.list_jobs(&JobFilter { limit: 100, ..JobFilter::default() }).await.unwrap();
    assert_eq!(ids(&all), [10_000, 9_000, 8_000, 7_000, 6_000, 5_000, 4_000, 3_000, 2_000, 1_000]);

    let kind = JobFilter { kind: Some("app.deploy".into()), limit: 100, ..JobFilter::default() };
    assert_eq!(ids(&s.list_jobs(&kind).await.unwrap()), [9_000, 7_000, 5_000, 3_000, 1_000]);

    let on_svc = JobFilter { resource: Some(svc.clone()), limit: 100, ..JobFilter::default() };
    assert_eq!(s.list_jobs(&on_svc).await.unwrap().len(), 5);

    let by_bob = JobFilter { principal: Some(bob.clone()), limit: 100, ..JobFilter::default() };
    assert!(s.list_jobs(&by_bob).await.unwrap().iter().all(|j| j.principal == bob));

    let since = JobFilter { since: Some(8_000), limit: 100, ..JobFilter::default() };
    assert_eq!(ids(&s.list_jobs(&since).await.unwrap()), [10_000, 9_000, 8_000]);

    // Pages of three, each starting before the last row of the previous one.
    let mut seen = Vec::new();
    let mut before = None;

    loop {
        let page = s.list_jobs(&JobFilter { before, limit: 3, ..JobFilter::default() }).await.unwrap();
        if page.is_empty() {
            break;
        }

        before = page.last().map(|j| j.created_at.0);
        seen.extend(ids(&page));
    }

    assert_eq!(seen, ids(&all));

    // Filters combine.
    let combined = JobFilter {
        kind: Some("app.deploy".into()),
        principal: Some(alice.clone()),
        since: Some(3_000),
        before: Some(9_000),
        limit: 100,
        ..JobFilter::default()
    };
    assert_eq!(ids(&s.list_jobs(&combined).await.unwrap()), [7_000, 5_000, 3_000]);
}

/// The `created_at:id` cursor: jobs created in the same millisecond are
/// paged without being skipped or repeated.
#[tokio::test]
async fn the_tie_safe_cursor_pages_jobs_of_the_same_millisecond() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let who = Principal::User(UserId::new());

    // Seven jobs in two milliseconds, plus one older.
    for at in [5_000, 5_000, 5_000, 5_000, 6_000, 6_000, 6_000, 1_000] {
        s.insert_job(job("app.deploy", EntityRef::platform(), &who), Timestamp(at)).await.unwrap();
    }

    let all = s.list_jobs(&JobFilter { limit: 100, ..JobFilter::default() }).await.unwrap();
    let mut seen = Vec::new();
    let mut cursor: Option<(i64, JobId)> = None;

    loop {
        let filter =
            JobFilter { before: cursor.map(|c| c.0), before_id: cursor.map(|c| c.1), limit: 2, ..JobFilter::default() };
        let page = s.list_jobs(&filter).await.unwrap();
        let Some(last) = page.last() else { break };
        cursor = Some((last.created_at.0, last.id));
        seen.extend(page.iter().map(|j| j.id));
    }

    assert_eq!(seen, all.iter().map(|j| j.id).collect::<Vec<_>>(), "every job once, in order");

    // A plain time still works, and skips the rest of that millisecond.
    let older = s.list_jobs(&JobFilter { before: Some(5_000), limit: 100, ..JobFilter::default() }).await.unwrap();
    assert_eq!(older.iter().map(|j| j.created_at.0).collect::<Vec<_>>(), [1_000]);
}
