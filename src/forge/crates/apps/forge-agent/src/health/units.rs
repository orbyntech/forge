//! The state of the adopted systemd units this node checks (D-298), as each
//! heartbeat pushes it to Forge.

use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use forge_proto::messages::{UnitState, UnitStates};

use super::descriptor::{Descriptor, descriptor_dir, load_all};

/// The same list is sent again this often, so Forge can add a unit that is
/// missing from it.
const RESEND: Duration = Duration::from_secs(300);
/// Sent for a unit that is not on the node (any more).
const NOT_FOUND: &str = "not_found";

/// The list last delivered (its hash) and when.
pub type LastPush = Option<(u64, Instant)>;

/// The adopted units and their state with the list's hash, when they changed
/// since `last` or [`RESEND`] passed. `None` on a node without systemd, and
/// when systemd does not answer: a short list would look like missing units.
pub async fn poll(last: LastPush) -> Option<(UnitStates, u64)> {
    let dir = descriptor_dir()?;

    if !super::service_manager_present() || !cfg!(target_os = "linux") {
        return None;
    }

    let all = tokio::task::spawn_blocking(move || load_all(dir)).await.ok()?;
    let mut units = Vec::new();

    for d in all.into_iter().filter(|d| !d.adopted_unit.is_empty()) {
        match crate::service::unit_active_state(&d.adopted_unit).await {
            Ok(s) => units.push(row(d, s.map(|(active, _)| active))),
            Err(e) => {
                tracing::debug!(unit = %d.adopted_unit, error = %e, "reading an adopted unit's state failed");
                return None;
            }
        }
    }

    let h = hash(&mut units);

    due(last, h).then_some((UnitStates { units }, h))
}

fn row(d: Descriptor, active: Option<String>) -> UnitState {
    UnitState {
        environment: d.environment,
        service: d.name,
        unit: d.adopted_unit,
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

fn due(last: LastPush, now: u64) -> bool {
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
    }
}
