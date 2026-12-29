//! The state of the systemd units this node checks, adopted (D-298) and
//! Forge's own (D-352), as each heartbeat pushes it to Forge.

use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use forge_proto::messages::{UnitState, UnitStates};

use super::descriptor::{Descriptor, descriptor_dir, load_all};

/// A list of states is sent again this often although nothing changed: Forge
/// then knows that the states are current, not only that no change arrived.
pub(crate) const RESEND: Duration = Duration::from_secs(60);
/// Sent for a unit that is not on the node (any more).
const NOT_FOUND: &str = "not_found";

/// The list last delivered (its hash) and when.
pub type LastPush = Option<(u64, Instant)>;

/// The units and their state with the list's hash, when they changed
/// since `last` or [`RESEND`] passed. `None` on a node without systemd, and
/// when systemd does not answer: a short list would look like missing units.
pub async fn poll(last: LastPush) -> Option<(UnitStates, u64)> {
    let dir = descriptor_dir()?;

    if !super::service_manager_present() || !cfg!(target_os = "linux") {
        return None;
    }

    let all = tokio::task::spawn_blocking(move || load_all(dir)).await.ok()?;
    let mut units = Vec::new();

    for d in all.into_iter().filter(|d| d.runtime == forge_catalog::Runtime::Systemd) {
        match crate::service::unit_active_state(&d.unit()).await {
            Ok(s) => units.push(row(d, s.map(|(active, _)| active))),
            Err(e) => {
                tracing::debug!(unit = %d.unit(), error = %e, "reading a unit's state failed");
                return None;
            }
        }
    }

    let h = hash(&mut units);

    due(last, h).then_some((UnitStates { units }, h))
}

fn row(d: Descriptor, active: Option<String>) -> UnitState {
    let unit = if d.adopted_unit.is_empty() { format!("{}.service", d.unit()) } else { d.adopted_unit };

    UnitState {
        environment: d.environment,
        service: d.name,
        unit,
        state: active.unwrap_or_else(|| NOT_FOUND.to_owned()),
    }
}

/// Sorts the rows, so the same units always give the same hash.
fn hash(units: &mut [UnitState]) -> u64 {
    units.sort_by(|a, b| (&a.environment, &a.service).cmp(&(&b.environment, &b.service)));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    units.hash(&mut h);

    h.finish()
}

/// Whether to send the list with hash `now` after `last`.
pub(crate) fn due(last: LastPush, now: u64) -> bool {
    last.is_none_or(|(sent, at)| sent != now || at.elapsed() >= RESEND)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(service: &str, state: &str) -> UnitState {
        UnitState {
            environment: "prod".into(),
            service: service.into(),
            unit: format!("{service}.service"),
            state: state.into(),
        }
    }

    #[test]
    fn units_are_pushed_at_start_and_when_one_changed() {
        let first = hash(&mut [unit("a", "active"), unit("b", "active")]);
        assert!(due(None, hash(&mut [])), "an empty list is sent at start too");
        let last = Some((first, Instant::now()));
        assert!(!due(last, hash(&mut [unit("b", "active"), unit("a", "active")])), "the order does not matter");
        assert!(due(last, hash(&mut [unit("a", "active"), unit("b", "inactive")])));
        let old = Instant::now().checked_sub(RESEND).map(|at| (first, at));
        assert!(old.is_none() || due(old, first), "unchanged, but said again");
    }
}
