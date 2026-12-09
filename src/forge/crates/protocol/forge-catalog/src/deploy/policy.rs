//! The resolved rollout policy a release carries.

use serde::{Deserialize, Serialize};

use super::{CanaryStep, Replacement, Strategy};

/// The resolved rollout policy a release carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolloutPolicy {
    pub strategy: Strategy,
    pub replacement: Replacement,
    /// Nodes per batch.
    pub batch_size: u32,
    #[serde(default)]
    pub steps: Vec<CanaryStep>,
    /// Approval before traffic first moves.
    #[serde(default)]
    pub approval: bool,
    pub approval_timeout_secs: u64,
    #[serde(default)]
    pub allow_downtime: bool,
    pub startup_timeout_secs: u64,
    pub stabilization_secs: u64,
    pub drain_secs: u64,
    pub auto_rollback: bool,
    pub retain_releases: u32,
}

impl Default for RolloutPolicy {
    fn default() -> Self {
        Self {
            strategy: Strategy::Rolling,
            replacement: Replacement::StopFirst,
            batch_size: 1,
            steps: Vec::new(),
            approval: false,
            approval_timeout_secs: 86_400,
            allow_downtime: true,
            startup_timeout_secs: 300,
            stabilization_secs: 10,
            drain_secs: 10,
            auto_rollback: false,
            retain_releases: 20,
        }
    }
}

impl RolloutPolicy {
    /// Two copies run side by side on a node during the rollout.
    #[must_use]
    pub fn slotted(&self) -> bool {
        match self.strategy {
            Strategy::Recreate => false,
            Strategy::Rolling | Strategy::Manual => self.replacement == Replacement::StartFirst,
            Strategy::BlueGreen | Strategy::Canary => true,
        }
    }
}
