//! How a failed or aborted rollout ends.

use forge_catalog::deploy::{Plan, RolloutPolicy, Slot, Step, Target};
use forge_core::deploy::{Deployment, DeploymentKind, DeploymentState};
use forge_jobs::StepContext;
use serde_json::json;

use super::{DeployJob, Run, Stop, server_of};
use crate::deploy::Starter;

impl DeployJob {
    /// Ends a failed or aborted rollout: removes new copies that never took
    /// traffic, frees the service and, when copies that took traffic remain
    /// and the policy allows, starts a rollback to the previous release.
    pub(super) async fn fail(
        &self,
        d: &mut Deployment,
        r: &Run<'_>,
        plan: &Plan,
        why: &str,
        aborted: bool,
        ctx: &StepContext,
    ) {
        self.event(d.id, "error", None, why.to_owned()).await;
        let slots = self.deploys.list_slots(r.app.id).await;
        let known = slots.is_ok();
        let slots = slots.unwrap_or_default();
        let started: Vec<&Target> =
            plan.steps.iter().take(usize::try_from(d.step + 1).unwrap_or(0)).flat_map(Step::started).collect();
        let mut switched = false;

        for t in started {
            let Ok(server) = server_of(&t.server_id) else { continue };
            let name = Slot::name(t.slot);
            let row = slots.iter().find(|s| s.server_id == server && s.slot == name);

            // Refused before it started: nothing to remove or to roll back.
            if known && row.is_none() {
                continue;
            }

            let took_traffic = row.is_some_and(|s| s.weight > 0) || t.slot.is_none() || !plan.slotted;
            if took_traffic {
                switched |= row.is_none_or(|s| s.release_number == d.release_number);
                continue;
            }

            match self.stop_one(d, r, t).await {
                Ok(()) => {}
                Err(Stop::Retry(m) | Stop::Failed(m) | Stop::Aborted(m)) => {
                    self.event(d.id, "warn", Some(server), format!("could not remove {}: {m}", r.copy(t))).await;
                }
            }
        }

        let way_back = way_back(d, &r.policy);
        let rollback = !aborted && switched && way_back.is_ok();
        d.state = if aborted { DeploymentState::Aborted } else { DeploymentState::Failed };
        d.error = Some(why.to_owned());
        d.finished_at = Some(self.clock.now());

        if let Err(e) = self.save(d).await {
            tracing::error!(deployment = %d.id, error = ?e, "could not record the failed deployment");
            return;
        }

        let action = if aborted { "deployment.aborted" } else { "deployment.failed" };
        self.audit(
            &r.principal,
            d,
            action,
            false,
            json!({ "service": r.app.name, "release": d.release_number, "error": why }),
        )
        .await;

        if !aborted && !rollback {
            self.explain(d, r, way_back.err().filter(|_| switched)).await;
        }

        if !rollback {
            return;
        }

        let Some(engine) = self.engine.get() else { return };
        let started = async {
            let prepared = self.service.prepare_release(&r.app, d.from_release).await?;
            let who = Starter {
                principal: ctx.job.principal.clone(),
                context: ctx.job.context,
                privileged_mounts: r.payload.privileged_mounts.clone(),
            };
            self.service.start(prepared, DeploymentKind::AutoRollback, &who, engine).await
        };

        match started.await {
            Ok(back) => {
                d.state = DeploymentState::RolledBack;
                let _ = self.save(d).await;
                self.event(
                    d.id,
                    "info",
                    None,
                    format!("rolling back to release {} (deployment {})", d.from_release, back.id),
                )
                .await;
            }
            Err(e) => {
                self.event(
                    d.id,
                    "error",
                    None,
                    format!("the rollback to release {} could not start: {e}", d.from_release),
                )
                .await
            }
        }
    }

    /// Says in the deployment's events what a failure without a rollback
    /// leaves behind: `down` is why the copies it replaced do not come back.
    async fn explain(&self, d: &Deployment, r: &Run<'_>, down: Option<&str>) {
        if let Some(why) = down {
            let message = format!("the copy that ran before is gone, and Forge does not roll back: {why}");
            self.event(d.id, "warn", None, message).await;
        }

        // A document or a new tag reaches the definition only once it is live.
        if d.kind == DeploymentKind::Apply && r.app.spec == r.release.spec && r.app.env == r.release.env {
            let message = "the service's saved definition is still the one that failed: the next deploy tries it \
                           again, unless you change it or roll back";
            self.event(d.id, "info", None, message.to_owned()).await;
        }
    }
}

/// Whether a failed `d` may go back to the release before it, or why not.
fn way_back(d: &Deployment, policy: &RolloutPolicy) -> Result<(), &'static str> {
    if d.kind != DeploymentKind::Apply {
        return Err("this deployment was a rollback itself");
    }

    if d.from_release == 0 {
        return Err("no release ran before this one");
    }

    if d.from_release == d.release_number {
        return Err("the release before is the same one");
    }

    if !policy.auto_rollback {
        return Err("automatic rollback is off for this release");
    }

    Ok(())
}
