//! Waits for a new copy to be ready.

use std::time::Duration;

use forge_catalog::deploy::Target;
use forge_core::deploy::Deployment;
use forge_core::model::SlotState;
use forge_jobs::StepError;

use super::gates::{Ready, failing_checks};
use super::{DeployJob, Done, PROBE_EVERY, PROBE_WAIT, Run, Stop, server_of};

impl DeployJob {
    /// Waits until copy `t` is ready, then stays ready for the
    /// stabilization period.
    pub(super) async fn gate_one(&self, d: &Deployment, r: &Run<'_>, t: &Target) -> Done {
        let server = server_of(&t.server_id)?;
        let (spec, _) = self.copy_spec(r, t).await?;

        // The copies of a step start together: this one may have run a while
        // before the slowest was up.
        let row = self.slot_row(r.app.id, server, t.slot).await?;
        let ran = row.filter(|s| s.state == SlotState::Started).map_or(0, |s| self.clock.now().0 - s.updated_at.0);
        let ran = Duration::from_millis(u64::try_from(ran).unwrap_or(0));
        let start = tokio::time::Instant::now();
        let deadline = start + Duration::from_secs(r.policy.startup_timeout_secs);
        let stable_for = Duration::from_secs(r.policy.stabilization_secs);
        let mut ready = Ready::default();
        let mut why = String::from("no answer yet");

        let healthy_after = loop {
            self.aborted(d.id).await?;

            match self.runner.send(&r.principal, r.app.workspace_id, server, "probe", &spec, PROBE_WAIT).await {
                Ok(out) if out["ready"] == true => {
                    let (since, restarted) = ready.ready(out["run"].as_str(), tokio::time::Instant::now());

                    if restarted {
                        "it restarted while Forge watched it".clone_into(&mut why);
                    }

                    if since.elapsed() >= stable_for {
                        break ran + (since - start);
                    }
                }
                Ok(out) => {
                    ready.lost();
                    why = failing_checks(&out);
                }
                // A node too old for `probe`: say so rather than wait.
                Err(StepError::Fatal(m)) if m.contains("unknown action") => {
                    return Err(Stop::Failed(format!(
                        "{} cannot probe copies: update its agent ({m})",
                        r.name(&t.server_id)
                    )));
                }
                Err(StepError::Fatal(m) | StepError::Retryable(m)) => {
                    ready.lost();
                    why = m;
                }
            }

            if tokio::time::Instant::now() >= deadline {
                if let Some(mut row) = self.slot_row(r.app.id, server, t.slot).await? {
                    row.state = SlotState::Failed;
                    row.updated_at = self.clock.now();
                    self.deploys.put_slot(&row).await?;
                }

                return Err(Stop::Failed(format!(
                    "{} did not become ready and stable within {}s: {why}",
                    r.copy(t),
                    r.policy.startup_timeout_secs
                )));
            }

            tokio::time::sleep(self.tick.min(PROBE_EVERY)).await;
        };

        if let Some(mut row) = self.slot_row(r.app.id, server, t.slot).await? {
            row.state = SlotState::Ready;
            row.updated_at = self.clock.now();
            self.deploys.put_slot(&row).await?;
        }

        self.event(
            d.id,
            "info",
            Some(server),
            format!("{} is ready: healthy after {:.1}s", r.copy(t), healthy_after.as_secs_f64()),
        )
        .await;

        Ok(())
    }
}
