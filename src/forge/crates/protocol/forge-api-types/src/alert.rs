//! Alerts: the alarm note bodies of `POST /alarms/{id}/acknowledge` and
//! `POST /alarms/{id}/notes`, and the answer of `GET /alarms/stats`.

use forge_core::AlertRuleId;
use serde::{Deserialize, Serialize};

/// A note for an alarm's timeline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NoteInput {
    /// Free text, at most 2000 characters.
    #[serde(default)]
    pub note: String,
}

/// Alarms of one day (UTC).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AlarmDay {
    /// Start of the day, epoch milliseconds.
    pub t: i64,
    pub fired: i64,
    pub resolved: i64,
}

/// How many alarms one rule fired in the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RuleFired {
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub rule_id: AlertRuleId,
    /// The rule's name, or its name when it last fired if it was deleted.
    pub rule_name: String,
    pub fired: i64,
}

/// Notification deliveries created in the window, by where they stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeliveryCounts {
    pub sent: i64,
    pub failed: i64,
    /// Waiting for an attempt, or being sent.
    pub pending: i64,
}

/// `GET /alarms/stats`: a workspace's alarm statistics since a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AlarmStats {
    /// Every day of the window, oldest first (at most 200).
    pub per_day: Vec<AlarmDay>,
    /// The rules that fired most, most first (at most 10).
    pub per_rule: Vec<RuleFired>,
    /// Mean time from firing to resolving of the alarms fired in the window
    /// that resolved, in milliseconds; `null` when none did.
    pub mttr_ms: Option<i64>,
    pub deliveries: DeliveryCounts,
}

#[cfg(test)]
mod tests;
