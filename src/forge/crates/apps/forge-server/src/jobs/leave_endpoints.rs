//! A copy that was removed from a node leaves the endpoints too (D-328).

use forge_core::deploy::SlotRecord;
use forge_core::{ServerId, ServiceId};
use forge_jobs::{StepContext, StepError};

use super::AppJob;

/// Whether endpoints may still send requests to a node with these copies. A
/// release that leaves a node puts them at 0% and re-applies the endpoints
/// before the removal; without copies, endpoints use the service's own port.
fn receives_traffic(copies: &[&SlotRecord]) -> bool {
    copies.is_empty() || copies.iter().any(|c| c.weight > 0)
}

impl AppJob {
    /// Whether endpoints may still send requests to `app` on `server`.
    pub(super) async fn served_there(&self, app: ServiceId, server: ServerId) -> Result<bool, StepError> {
        let rows = self.deploys.list_slots(app).await.map_err(|e| StepError::Retryable(e.to_string()))?;

        Ok(receives_traffic(&rows.iter().filter(|r| r.server_id == server).collect::<Vec<_>>()))
    }

    /// Re-applies the endpoints of `app` after a copy of it was removed, so
    /// no edge keeps sending requests to it. The copy is gone either way: an
    /// edge that cannot be reached, or an endpoint left without any copy, is
    /// noted in the job's state and does not fail the removal.
    pub(super) async fn leave_endpoints(&self, ctx: &mut StepContext, app: ServiceId) {
        let Some(effects) = self.effects.get() else { return };

        match effects.reapply_endpoints(app).await {
            Ok(applied) => ctx.set_state("endpoints_applied", applied.into()),
            Err(e) => {
                tracing::warn!(service = %app, error = %e, "an endpoint may still list a removed copy");
                ctx.set_state("endpoints_error", e.to_string().into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use forge_core::Timestamp;
    use forge_core::model::SlotState;

    use super::*;

    fn copy(weight: u32) -> SlotRecord {
        SlotRecord {
            service_id: ServiceId::new(),
            server_id: ServerId::new(),
            slot: "a".into(),
            release_number: 1,
            weight,
            state: SlotState::Ready,
            ports: serde_json::json!({}),
            updated_at: Timestamp(0),
        }
    }

    #[test]
    fn a_node_that_was_drained_first_needs_no_second_apply() {
        let (serves, drained) = (copy(100), copy(0));
        assert!(receives_traffic(&[]));
        assert!(receives_traffic(&[&drained, &serves]));
        assert!(!receives_traffic(&[&drained]));
    }
}
