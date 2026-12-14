//! Alarm statistics of a workspace (#11): alarms fired and resolved per day,
//! the rules that fire most, the mean time to resolve, and how notification
//! deliveries fared, over a window of days.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::alert_stats::{AlarmStatsQuery, DeliveryCounts};
use forge_core::alerts::AlertRepository;
use forge_core::time_buckets::{BucketWidth, TimeWindow};
use forge_core::{AlertRuleId, Clock, DomainResult, Timestamp, WorkspaceId};

/// Rules listed in [`AlarmSummary::per_rule`].
pub const TOP_RULES: u32 = 10;

/// Alarms of one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DayCount {
    /// Start of the day (UTC), epoch ms.
    pub t: i64,
    pub fired: i64,
    pub resolved: i64,
}

/// Alarms one rule fired in the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFired {
    pub rule_id: AlertRuleId,
    /// The rule's name now, or its name when it last fired if it is gone.
    pub rule_name: String,
    pub fired: i64,
}

/// A workspace's alarm statistics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmSummary {
    /// Every day of the window, oldest first.
    pub per_day: Vec<DayCount>,
    /// The rules that fired most, most first (at most [`TOP_RULES`]).
    pub per_rule: Vec<RuleFired>,
    /// Mean time from firing to resolving of the alarms fired in the window
    /// that resolved; `None` when none did.
    pub mttr_ms: Option<i64>,
    /// Notification deliveries created in the window.
    pub deliveries: DeliveryCounts,
}

/// Computes alarm statistics.
#[derive(Debug, Clone)]
pub struct AlertStats {
    pub counts: Arc<dyn AlarmStatsQuery>,
    pub alerts: Arc<dyn AlertRepository>,
    pub clock: Arc<dyn Clock>,
}

impl AlertStats {
    /// `workspace`'s statistics from `since` (default: 30 days back) to now,
    /// in days (at most 200).
    pub async fn summary(&self, workspace: WorkspaceId, since: Option<Timestamp>) -> DomainResult<AlarmSummary> {
        let window = TimeWindow::new(since, self.clock.now(), BucketWidth::Day);
        let counts = self.counts.alarm_counts(workspace, &window, TOP_RULES).await?;
        let mut per_day: Vec<DayCount> = window.starts().map(|t| DayCount { t, ..DayCount::default() }).collect();

        // Buckets outside the window (none, unless the clock moved back) are dropped.
        for b in &counts.fired {
            if let Some(d) = usize::try_from(b.bucket).ok().and_then(|i| per_day.get_mut(i)) {
                d.fired += b.count;
            }
        }

        for b in &counts.resolved {
            if let Some(d) = usize::try_from(b.bucket).ok().and_then(|i| per_day.get_mut(i)) {
                d.resolved += b.count;
            }
        }

        let names: HashMap<AlertRuleId, String> =
            self.alerts.list_rules(Some(workspace)).await?.into_iter().map(|r| (r.id, r.name)).collect();
        let per_rule = counts
            .per_rule
            .into_iter()
            .map(|r| RuleFired {
                rule_name: names.get(&r.rule_id).cloned().unwrap_or(r.title),
                rule_id: r.rule_id,
                fired: r.fired,
            })
            .collect();
        let mttr_ms = (counts.resolved_alarms > 0).then(|| counts.resolve_ms_total / counts.resolved_alarms);

        Ok(AlarmSummary { per_day, per_rule, mttr_ms, deliveries: counts.deliveries })
    }
}

#[cfg(test)]
mod tests;
