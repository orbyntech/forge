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
