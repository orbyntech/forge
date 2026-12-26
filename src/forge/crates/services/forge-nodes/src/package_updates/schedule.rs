//! When each node is asked for its builds within a pass: a small delay that
//! depends only on the node, so nodes do not all refresh their package
//! lists in the same minute, and a restart gives each the same delay again.

use std::time::Duration;

use forge_core::model::{Installation, Job, JobStatus};
use forge_core::{InstallationId, ServerId, Timestamp};
use serde_json::Value;

use crate::jobs::package;

/// The time one pass spreads its checks over.
const SPREAD: Duration = Duration::from_secs(15 * 60);

/// A check younger than this is not repeated, so a restart in the middle of
/// a pass does not ask the same nodes twice.
const RECENT: Duration = Duration::from_secs(3600);

/// One installation to check, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedCheck {
    pub at: Timestamp,
    pub installation: InstallationId,
}

/// The node's delay within a pass: FNV-1a over its id, modulo [`SPREAD`].
/// Written out because it must not change between builds.
pub fn node_delay(server: ServerId) -> Duration {
    let hash = server
        .to_string()
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));

    Duration::from_secs(hash % SPREAD.as_secs())
}

/// The checks of a pass that starts at `now`, in the order they are due.
/// Installations on one node share its delay.
pub(super) fn plan<'a>(installations: impl Iterator<Item = &'a Installation>, now: Timestamp) -> Vec<PlannedCheck> {
    let mut checks: Vec<PlannedCheck> =
        installations.map(|i| PlannedCheck { at: now.plus(node_delay(i.server_id)), installation: i.id }).collect();
    checks.sort_by_key(|c| c.at);

    checks
}

/// Whether `last`, an installation's last job, is a version check that is
/// still open or succeeded within [`RECENT`].
pub(super) fn checked_recently(last: &Job, now: Timestamp) -> bool {
    let check = last.kind == package::KIND && last.payload.get("action").and_then(Value::as_str) == Some("versions");
    let failed = matches!(last.status, JobStatus::Failed | JobStatus::Cancelled);

    check && !failed && last.created_at > now.minus(RECENT)
}

/// How long from `now` until `at` (zero when it has passed).
pub(super) fn until(at: Timestamp, now: Timestamp) -> Duration {
    Duration::from_millis(u64::try_from(at.0.saturating_sub(now.0)).unwrap_or(0))
}

#[cfg(test)]
mod tests;
