use forge_core::model::{InstanceDesired, InstanceRole};
use forge_core::{ServerId, Timestamp};
use forge_rules::Value;

use super::*;

fn copy(service: ServiceId, status: InstanceStatus, at: i64) -> ServiceInstance {
    ServiceInstance {
        service_id: service,
        server_id: ServerId::new(),
        role: InstanceRole::Active,
        status,
        state: None,
        observed_at: None,
        last_job_id: None,
        last_error: None,
        updated_at: Timestamp(at),
        desired: InstanceDesired::Running,
        deployed_release: None,
        exit_code: None,
    }
}

/// A rollout from 100 to 200, or still under way.
fn rollout(service: ServiceId, state: DeploymentState) -> NewestRollout {
    let finished_at = (!state.active()).then_some(Timestamp(200));

    NewestRollout { service, state, started_at: Timestamp(100), finished_at, replaced: false }
}

/// The states of a service's copies and of the service itself.
fn states(copies: &[ServiceInstance], r: NewestRollout) -> (Vec<String>, Vec<String>) {
    let all = deploy_samples(copies, &[r], Pass::at(1_000));
    let (nodes, service): (Vec<_>, Vec<_>) = all.into_iter().partition(|s| s.server.is_some());
    let words = |all: Vec<SeriesSample>| {
        all.into_iter()
            .map(|s| match s.sample.value {
                Some(Value::State(w)) => w,
                other => panic!("no state: {other:?}"),
            })
            .collect()
    };

    (words(nodes), words(service))
}

#[test]
fn a_release_that_fails_beside_the_old_one_fails_for_the_service() {
    let id = ServiceId::new();
    let serving = [copy(id, InstanceStatus::Deployed, 150)];
    let service = |state| states(&serving, rollout(id, state)).1;

    assert_eq!(service(DeploymentState::Failed), ["failed"]);
    assert_eq!(service(DeploymentState::RolledBack), ["failed"], "the release still did not go live");
    assert_eq!(service(DeploymentState::Running), ["deploying"]);
    assert_eq!(service(DeploymentState::Succeeded), ["deployed"]);
    assert_eq!(service(DeploymentState::Aborted), ["deployed"], "stopped on request");
    assert_eq!(states(&serving, rollout(id, DeploymentState::Failed)).0, ["deployed"]);
}

#[test]
fn one_failed_rollout_is_one_failure() {
    let id = ServiceId::new();
    let copies = [copy(id, InstanceStatus::Failed, 150), copy(id, InstanceStatus::Deployed, 50)];

    // Also in the moment before the rollout itself has ended.
    let (nodes, service) = states(&copies, rollout(id, DeploymentState::Running));
    assert_eq!((nodes, service), (vec!["deployed".to_owned()], vec!["deploying".to_owned()]));
    let (nodes, service) = states(&copies, rollout(id, DeploymentState::Failed));
    assert_eq!((nodes, service), (vec!["deployed".to_owned()], vec!["failed".to_owned()]));
}

#[test]
fn a_copy_that_fails_outside_the_rollout_counts_by_itself() {
    let id = ServiceId::new();

    for at in [99, 201] {
        let (nodes, _) = states(&[copy(id, InstanceStatus::Failed, at)], rollout(id, DeploymentState::Failed));
        assert_eq!(nodes, ["failed"], "failed at {at}");
    }
}

#[test]
fn a_later_deploy_in_place_ends_the_failure() {
    let id = ServiceId::new();
    let old = NewestRollout { replaced: true, ..rollout(id, DeploymentState::Failed) };

    assert_eq!(states(&[copy(id, InstanceStatus::Deployed, 300)], old).1, ["deployed"]);

    // That deploy failed by itself.
    assert_eq!(states(&[copy(id, InstanceStatus::Failed, 150)], old).0, ["failed"]);
}
