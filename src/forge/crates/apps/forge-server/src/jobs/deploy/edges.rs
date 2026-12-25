//! What a side-by-side rollout asks of the edges in front of the service:
//! before the first copy starts, that they can split a path rule's traffic;
//! before a new copy takes traffic, that they reach it.

use forge_catalog::deploy::{Plan, Slot, Step, Weight};
use forge_core::deploy::{Deployment, SlotRecord};
use forge_core::{DeploymentId, ServiceId};
use forge_ingress::sites::EdgeCheck;

use super::{DeployJob, Done, Run, Stop, server_of};

/// Whether `weight` shares the traffic between two copies. At 0 and 100 one
/// copy has it all, and an endpoint needs no weights.
const fn is_split(weight: u32) -> bool {
    weight != 0 && weight != 100
}

fn splits_traffic(steps: &[Step]) -> bool {
    steps.iter().any(|s| matches!(s, Step::Route { weights } if weights.iter().any(|w| is_split(w.weight))))
}

impl DeployJob {
    /// Before the first step: the edges can do what the plan needs, and the
    /// copies it replaces are on record.
    pub(super) async fn before_rollout(&self, d: &Deployment, r: &Run<'_>, plan: &Plan) -> Done {
        if d.step == 0 && splits_traffic(&plan.steps) {
            self.edges_split_rules(d.id, r.app.id).await?;
        }

        self.record_replaced(d, r, plan).await
    }

    /// Refuses a rollout that shares the traffic of a path rule on an edge
    /// that cannot: it would refuse the endpoint halfway through.
    async fn edges_split_rules(&self, d: DeploymentId, app: ServiceId) -> Done {
        self.ask_edges(d, app, EdgeCheck::RuleWeights).await
    }

    /// Before `weights` are written: every edge connects to the copies that
    /// take their first traffic. A repeated step finds the weights written
    /// and asks nothing.
    pub(super) async fn check_new_copies(
        &self,
        d: &Deployment,
        r: &Run<'_>,
        rows: &[SlotRecord],
        weights: &[Weight],
    ) -> Done {
        let mut new = Vec::new();

        for w in weights.iter().filter(|w| w.weight > 0 && w.slot.is_some()) {
            let server = server_of(&w.server_id)?;
            let name = Slot::name(w.slot);
            new.extend(rows.iter().find(|s| s.server_id == server && s.slot == name && s.weight == 0).cloned());
        }

        if new.is_empty() {
            return Ok(());
        }

        self.ask_edges(d.id, r.app.id, EdgeCheck::Reach(&new)).await
    }

    /// Runs `check`: what stops the rollout is the error, the rest is a
    /// warning in the deployment's events.
    async fn ask_edges(&self, d: DeploymentId, app: ServiceId, check: EdgeCheck<'_>) -> Done {
        let mut stops = Vec::new();

        for f in self.effects()?.check_edges(app, check).await? {
            if f.blocks() {
                stops.push(f.to_string());
            } else {
                self.event(d, "warn", None, f.to_string()).await;
            }
        }

        if stops.is_empty() {
            return Ok(());
        }

        Err(Stop::Failed(stops.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes(weights: &[u32]) -> Vec<Step> {
        weights
            .iter()
            .map(|w| Step::Route { weights: vec![Weight { server_id: "n".into(), slot: Some(Slot::A), weight: *w }] })
            .collect()
    }

    #[test]
    fn only_a_canary_splits_traffic() {
        assert!(splits_traffic(&routes(&[10, 100])));
        assert!(!splits_traffic(&routes(&[0, 100])), "blue-green moves it all at once");
        assert!(!splits_traffic(&routes(&[])));
    }
}
