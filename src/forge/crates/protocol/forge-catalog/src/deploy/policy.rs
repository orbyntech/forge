//! The resolved rollout policy a release carries.

use serde::{Deserialize, Serialize};

use super::{CanaryStep, DocError, Replacement, Secs, Strategy};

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
    /// A document turned `auto_rollback` off (`rollback.automatic: false`),
    /// so later deploys without a document leave it off too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rollback_declined: bool,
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
            stabilization_secs: 5,
            drain_secs: 10,
            auto_rollback: true,
            rollback_declined: false,
            retain_releases: 20,
        }
    }
}

/// Longest wait for a new copy to become ready.
pub(super) const MAX_STARTUP_SECS: u64 = 3 * 3_600;
/// Longest time a copy must stay ready, and drains.
pub(super) const MAX_HOLD_SECS: u64 = 3_600;

/// What someone picked for a service's ordinary deploys; the rest comes
/// from its last release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RolloutChoice {
    pub strategy: Option<Strategy>,
    pub startup_timeout_secs: Option<u64>,
    pub stabilization_secs: Option<u64>,
    pub drain_secs: Option<u64>,
}

impl RolloutChoice {
    /// This choice, then `earlier` for what it leaves out.
    #[must_use]
    pub fn or(self, earlier: Self) -> Self {
        Self {
            strategy: self.strategy.or(earlier.strategy),
            startup_timeout_secs: self.startup_timeout_secs.or(earlier.startup_timeout_secs),
            stabilization_secs: self.stabilization_secs.or(earlier.stabilization_secs),
            drain_secs: self.drain_secs.or(earlier.drain_secs),
        }
    }

    pub fn check(&self) -> Result<(), DocError> {
        if self.startup_timeout_secs.is_some_and(|s| s == 0 || s > MAX_STARTUP_SECS) {
            return Err(DocError::new("startup_timeout_secs", "between 1s and 3h"));
        }

        if self.stabilization_secs.is_some_and(|s| s > MAX_HOLD_SECS) {
            return Err(DocError::new("stabilization_secs", "at most 1h"));
        }

        if self.drain_secs.is_some_and(|s| s > MAX_HOLD_SECS) {
            return Err(DocError::new("drain_secs", "at most 1h"));
        }

        Ok(())
    }
}

/// The canary of someone who picks only the word: a tenth of the traffic for
/// a minute, half for a minute, then all of it.
fn default_steps() -> Vec<CanaryStep> {
    [(10, 60), (50, 60), (100, 0)]
        .map(|(weight, pause)| CanaryStep { weight, pause: Secs(pause), approval: false, analysis: None })
        .to_vec()
}

impl RolloutPolicy {
    /// This policy with what someone picked.
    #[must_use]
    pub fn with(self, c: &RolloutChoice) -> Self {
        let strategy = c.strategy.unwrap_or(self.strategy);
        let p = self.with_strategy(strategy);

        Self {
            startup_timeout_secs: c.startup_timeout_secs.unwrap_or(p.startup_timeout_secs),
            stabilization_secs: c.stabilization_secs.unwrap_or(p.stabilization_secs),
            drain_secs: c.drain_secs.unwrap_or(p.drain_secs),
            ..p
        }
    }

    /// The policy of the next deploy without a document. Releases made that
    /// way before 0.1.9 have automatic rollback off though nobody chose so.
    #[must_use]
    pub fn for_next_deploy(self, from_document: bool) -> Self {
        let rollback_declined = !self.auto_rollback && (self.rollback_declined || from_document);

        Self { auto_rollback: !rollback_declined, rollback_declined, ..self }
    }

    /// This policy with `strategy` instead of its own: the timings, batches
    /// and approvals stay, new copies start first. The same strategy keeps
    /// everything, such as the steps of a canary.
    #[must_use]
    pub fn with_strategy(self, strategy: Strategy) -> Self {
        if self.strategy == strategy {
            return self;
        }

        let steps = if strategy == Strategy::Canary { default_steps() } else { Vec::new() };

        Self { strategy, steps, replacement: Replacement::StartFirst, allow_downtime: false, ..self }
    }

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
