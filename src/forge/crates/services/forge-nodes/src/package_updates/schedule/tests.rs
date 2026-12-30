use std::collections::{BTreeMap, HashSet};

use forge_core::model::{InstallationStatus, UpdatePolicy};
use forge_core::{AuthzContext, EntityRef, JobId, Principal, UserId, WorkspaceId};
use serde_json::json;

use super::*;

fn installation(server: ServerId) -> Installation {
    Installation {
        id: InstallationId::new(),
        workspace_id: WorkspaceId::new(),
        server_id: server,
        package: "nginx".into(),
        version: "distro".into(),
        params: BTreeMap::new(),
        status: InstallationStatus::Installed,
        state: None,
        observed_at: None,
        env: BTreeMap::new(),
        last_job_id: None,
        last_error: None,
        versions: None,
        update_policy: UpdatePolicy::Notify,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    }
}

#[test]
fn checks_are_spread_and_the_same_after_a_restart() {
    let mut all: Vec<Installation> = (0..100).map(|_| installation(ServerId::new())).collect();
    all.push(installation(all[0].server_id));
    let start = Timestamp(1_000_000);
    let first = plan(all.iter(), start);

    assert_eq!(first.len(), all.len());
    assert!(first.windows(2).all(|w| w[0].at <= w[1].at), "in the order they are due");
    assert!(first.iter().all(|c| c.at >= start && c.at < start.plus(SPREAD)));

    let minutes: HashSet<i64> = first.iter().map(|c| (c.at.0 - start.0) / 60_000).collect();
    assert!(minutes.len() > 5, "spread over the window, not one minute: {minutes:?}");

    let due = |checks: &[PlannedCheck], i: &Installation| checks.iter().find(|c| c.installation == i.id).unwrap().at.0;
    assert_eq!(due(&first, &all[0]), due(&first, &all[100]), "one node, one delay");

    // A later start moves every check by the same amount.
    let again = plan(all.iter(), start.plus(Duration::from_secs(60)));

    for i in &all {
        assert_eq!(due(&again, i) - due(&first, i), 60_000);
    }
}

#[test]
fn a_recent_check_is_not_repeated() {
    let now = Timestamp(100 * 3_600_000);

    let job = |action: &str, status: JobStatus, age: Duration| Job {
        id: JobId::new(),
        kind: package::KIND.into(),
        workspace_id: None,
        resource: EntityRef::platform(),
        principal: Principal::User(UserId::new()),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({ "action": action }),
        state: json!({}),
        status,
        current_step: 0,
        attempts: 0,
        max_attempts: 2,
        next_run_at: now,
        lease_owner: None,
        lease_expires_at: None,
        lease_token: 0,
        last_error: None,
        created_at: now.minus(age),
        updated_at: now,
    };
    let minute = Duration::from_secs(60);

    assert!(checked_recently(&job("versions", JobStatus::Succeeded, minute), now));
    assert!(checked_recently(&job("versions", JobStatus::Running, minute), now));
    assert!(!checked_recently(&job("versions", JobStatus::Failed, minute), now));
    assert!(!checked_recently(&job("versions", JobStatus::Succeeded, minute * 61), now));
    assert!(!checked_recently(&job("install", JobStatus::Succeeded, minute), now));
}

#[test]
fn a_time_that_has_passed_is_due_at_once() {
    assert_eq!(until(Timestamp(5_000), Timestamp(2_000)), Duration::from_secs(3));
    assert_eq!(until(Timestamp(2_000), Timestamp(5_000)), Duration::ZERO);
}
