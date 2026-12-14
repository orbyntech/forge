use std::sync::Mutex;

use async_trait::async_trait;
use forge_core::alert_stats::{AlarmCounts, BucketCount, RuleCount};
use forge_core::alerts::{AlertRule, RuleScope, Severity};
use forge_core::{ManualClock, Principal, UserId};
use forge_store::Store;
use serde_json::json;

use super::*;

const DAY: i64 = 86_400_000;

/// Answers canned counts and keeps the window it was asked for.
#[derive(Debug, Default)]
struct Canned {
    counts: AlarmCounts,
    asked: Mutex<Option<TimeWindow>>,
}

#[async_trait]
impl AlarmStatsQuery for Canned {
    async fn alarm_counts(&self, _: WorkspaceId, window: &TimeWindow, rules: u32) -> DomainResult<AlarmCounts> {
        assert_eq!(rules, TOP_RULES);
        *self.asked.lock().unwrap() = Some(*window);

        Ok(self.counts.clone())
    }
}

#[tokio::test]
async fn a_summary_fills_every_day_names_rules_and_averages_resolve_times() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let ws = WorkspaceId::new();
    let renamed = AlertRule {
        id: AlertRuleId::new(),
        workspace_id: ws,
        name: "CPU very high".into(),
        description: String::new(),
        enabled: true,
        severity: Severity::Major,
        scope: RuleScope::Servers { ids: vec![] },
        subject: "node.cpu.percent".into(),
        spec: json!({}),
        revision: 1,
        created_by: Principal::User(UserId::new()),
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    };
    store.create_rule(&renamed).await.unwrap();
    let gone = AlertRuleId::new();
    let counts = Arc::new(Canned {
        counts: AlarmCounts {
            fired: vec![BucketCount { bucket: 0, count: 3 }, BucketCount { bucket: 2, count: 1 }],
            resolved: vec![BucketCount { bucket: 2, count: 2 }, BucketCount { bucket: 7, count: 9 }],
            per_rule: vec![
                RuleCount { rule_id: renamed.id, title: "CPU high".into(), fired: 3 },
                RuleCount { rule_id: gone, title: "Disk full".into(), fired: 1 },
            ],
            resolved_alarms: 2,
            resolve_ms_total: 3_000,
            deliveries: DeliveryCounts { sent: 4, failed: 1, pending: 0 },
        },
        asked: Mutex::default(),
    });
    let stats = AlertStats {
        counts: counts.clone(),
        alerts: store,
        clock: Arc::new(ManualClock::new(Timestamp(100 * DAY + 5))),
    };

    let s = stats.summary(ws, Some(Timestamp(98 * DAY + 7))).await.unwrap();
    assert_eq!(*counts.asked.lock().unwrap(), Some(TimeWindow { from: Timestamp(98 * DAY), step_ms: DAY, count: 3 }));
    assert_eq!(
        s.per_day,
        [
            DayCount { t: 98 * DAY, fired: 3, resolved: 0 },
            DayCount { t: 99 * DAY, fired: 0, resolved: 0 },
            DayCount { t: 100 * DAY, fired: 1, resolved: 2 },
        ]
    );
    let names: Vec<&str> = s.per_rule.iter().map(|r| r.rule_name.as_str()).collect();
    assert_eq!(names, ["CPU very high", "Disk full"], "the current name, or the last one seen");
    assert_eq!(s.mttr_ms, Some(1_500));
    assert_eq!(s.deliveries.sent, 4);

    // Without `since`: the last 30 days.
    stats.summary(ws, None).await.unwrap();
    assert_eq!(counts.asked.lock().unwrap().map(|w| w.count), Some(31));
}

#[tokio::test]
async fn no_resolved_alarm_means_no_mean_time_to_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let stats = AlertStats {
        counts: Arc::new(Canned::default()),
        alerts: store,
        clock: Arc::new(ManualClock::new(Timestamp(100 * DAY))),
    };

    let s = stats.summary(WorkspaceId::new(), None).await.unwrap();
    assert_eq!((s.mttr_ms, s.per_day.len()), (None, 31));
    assert!(s.per_day.iter().all(|d| d.fired == 0 && d.resolved == 0));
}
