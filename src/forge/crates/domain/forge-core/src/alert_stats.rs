//! Alarm statistics of a workspace (#11): alarms fired and resolved over
//! time, the rules that fire most, how long alarms take to resolve, and how
//! their notifications fared. Read by the alerts overview and `forge alerts
//! stats`.

use async_trait::async_trait;

use crate::time_buckets::TimeWindow;
use crate::{AlertRuleId, DomainResult, WorkspaceId};

/// How many alarms of one bucket of time. `bucket` counts steps from the
/// start of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BucketCount {
    pub bucket: i64,
    pub count: i64,
}

/// How many alarms one rule fired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleCount {
    pub rule_id: AlertRuleId,
    /// The alarm title (the rule's name when it fired).
    pub title: String,
    pub fired: i64,
}

/// Notification deliveries by where they stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeliveryCounts {
    pub sent: i64,
    pub failed: i64,
    /// Waiting for an attempt, or being sent.
    pub pending: i64,
}

/// The raw counts behind a workspace's alarm statistics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlarmCounts {
    /// Alarms fired in the window, per bucket (empty buckets left out).
    pub fired: Vec<BucketCount>,
    /// Alarms resolved in the window, per bucket (empty buckets left out).
    pub resolved: Vec<BucketCount>,
    /// Alarms fired in the window per rule, most first.
    pub per_rule: Vec<RuleCount>,
    /// Alarms fired in the window that have resolved, and the sum of their
    /// times from firing to resolving (ms).
    pub resolved_alarms: i64,
    pub resolve_ms_total: i64,
    /// Notification deliveries created in the window.
    pub deliveries: DeliveryCounts,
}

/// Reads alarm statistics.
#[async_trait]
pub trait AlarmStatsQuery: Send + Sync + std::fmt::Debug {
    /// The counts of `workspace`'s alarms and deliveries in `window`, with
    /// at most `rules` rules.
    async fn alarm_counts(&self, workspace: WorkspaceId, window: &TimeWindow, rules: u32) -> DomainResult<AlarmCounts>;
}
