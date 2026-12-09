//! The high-availability readiness report of a Swarm service.

use serde::{Deserialize, Serialize};

use super::*;

/// One high-availability check of a Swarm service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaCheck {
    pub name: String,
    pub ok: bool,
    /// What to change when it fails.
    pub hint: String,
}

/// How well a service survives losing a node or a manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaReport {
    /// Share of checks that pass, 0–100.
    pub score: u8,
    pub checks: Vec<HaCheck>,
}

/// The HA readiness of a service with `settings`, a health check or not,
/// in a swarm with `managers` managers.
#[must_use]
pub fn ha_report(settings: &SwarmSettings, has_healthcheck: bool, managers: usize) -> HaReport {
    let check = |name: &str, ok: bool, hint: &str| HaCheck { name: name.into(), ok, hint: hint.into() };
    let global = settings.mode == ServiceMode::Global;
    let checks = vec![
        check("More than one task", global || settings.replicas >= 2, "Run at least 2 replicas, or global mode"),
        check(
            "Tasks spread over nodes",
            global || !settings.spread.is_empty() || settings.max_per_node == 1,
            "Spread over a node label (e.g. node.labels.zone) or allow 1 task per node",
        ),
        check("Health check", has_healthcheck, "Add a health check so Swarm replaces unhealthy tasks"),
        check(
            "Restarts on failure",
            settings.restart.condition != RestartCondition::None,
            "Set the restart condition to any or on-failure",
        ),
        check(
            "Rolls back a failed update",
            settings.update.failure_action == FailureAction::Rollback,
            "Set the update failure action to rollback",
        ),
        check("Manager quorum survives a failure", managers >= 3, "Run 3 or 5 managers"),
    ];
    let passed = checks.iter().filter(|c| c.ok).count();
    let score = u8::try_from(passed * 100 / checks.len()).unwrap_or(100);

    HaReport { score, checks }
}
