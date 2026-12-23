use super::*;

const HOUR: i64 = 3_600_000;

#[test]
fn buckets_are_filled_with_totals_failures_and_rollbacks() {
    let w = TimeWindow { from: Timestamp(0), step_ms: HOUR, count: 3 };
    let counts = [
        FeedStateCount { bucket: 0, state: DeploymentState::Succeeded, count: 4 },
        FeedStateCount { bucket: 0, state: DeploymentState::Failed, count: 1 },
        FeedStateCount { bucket: 2, state: DeploymentState::RolledBack, count: 2 },
        FeedStateCount { bucket: 9, state: DeploymentState::Failed, count: 5 },
        FeedStateCount { bucket: -1, state: DeploymentState::Failed, count: 5 },
    ];

    assert_eq!(
        fill(&w, &counts),
        [
            FeedBucket { t: 0, total: 5, failed: 1, rolled_back: 0 },
            FeedBucket { t: HOUR, total: 0, failed: 0, rolled_back: 0 },
            FeedBucket { t: 2 * HOUR, total: 2, failed: 0, rolled_back: 2 },
        ]
    );
}

#[test]
fn a_runs_state_comes_from_its_jobs() {
    let c = |active, failed, cancelled| RunJobCounts { active, failed, cancelled }.state();

    assert_eq!(c(1, 1, 0), DeploymentState::Running);
    assert_eq!(c(0, 1, 1), DeploymentState::Failed);
    assert_eq!(c(0, 0, 1), DeploymentState::Aborted);
    assert_eq!(c(0, 0, 0), DeploymentState::Succeeded);
}

#[test]
fn sources_round_trip() {
    for s in [
        DeploySource::Release,
        DeploySource::Manual,
        DeploySource::Webhook,
        DeploySource::Stack,
        DeploySource::TagWatch,
    ] {
        assert_eq!(DeploySource::parse(s.as_str()), Some(s));
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::Value::from(s.as_str()));
    }
}
