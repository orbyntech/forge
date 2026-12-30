//! What an action's answer changes on record.

use std::time::Duration;

use forge_core::{ServiceId, Timestamp};
use forge_jobs::{StepContext, StepError};
use serde_json::Value;

use super::{AppJob, payload, retry};

impl AppJob {
    /// The state the node reported in `out`, in the service runtime's own
    /// words (Docker's for a container, systemd's for a native service).
    async fn reported_state(&self, service: ServiceId, out: &Value) -> Result<Option<String>, StepError> {
        let Some(reported) = out.get("state").and_then(Value::as_str) else { return Ok(None) };
        let app = self.apps.get_service(service).await.map_err(retry)?;

        let state = match app.as_ref().and_then(|a| a.runtime.known()) {
            Some(runtime) => runtime.instance_state(reported),
            None => reported.to_owned(),
        };

        Ok(Some(state))
    }

    pub(super) async fn await_result(&self, ctx: &mut StepContext) -> Result<(), StepError> {
        let p = payload(ctx)?;

        let op = match ctx.state_value("operation_id").and_then(Value::as_str).map(str::to_owned) {
            Some(op) if self.hub.is_tracked(&op) => op,
            _ => {
                self.dispatch(ctx).await?;
                ctx.state_value("operation_id").and_then(Value::as_str).unwrap_or_default().to_owned()
            }
        };

        let wait =
            if matches!(p.action.as_str(), "deploy") { Duration::from_secs(35 * 60) } else { Duration::from_secs(90) };
        let app = self.apps.get_service(p.service_id).await.map_err(retry)?;

        let wait = match &app {
            Some(app) => self.wait_with_stop(app, p.server_id, &p.action, wait).await?,
            None => wait,
        };

        let result = self.hub.wait(&op, wait).await.ok_or_else(|| retry("the node did not report a result in time"))?;
        if !result.ok {
            let message = result.error.clone();
            let deploy = p.action == "deploy";
            self.update(&p, ctx, |i| {
                if deploy {
                    i.status = forge_core::model::InstanceStatus::Failed;
                } else if i.status.as_str().ends_with("ing") || i.status.as_str() == "running-job" {
                    i.status = forge_core::model::InstanceStatus::Deployed;
                }

                i.last_error = Some(message.clone());
            })
            .await?;

            return Err(StepError::Fatal(message));
        }

        let out: Value = serde_json::from_str(&result.output).unwrap_or(Value::Null);
        ctx.set_state("output", out.clone());

        if p.action == "remove" {
            self.sync_app_root(ctx, &p, false).await?;
            let served = self.served_there(p.service_id, p.server_id).await?;
            self.apps.delete_instance(p.service_id, p.server_id).await.map_err(retry)?;

            if served {
                self.leave_endpoints(ctx, p.service_id).await;
            }

            return Ok(());
        }

        if matches!(p.action.as_str(), "deploy" | "prepare") {
            if let Some(user) = out.get("user").and_then(Value::as_str) {
                self.audit_account(ctx, &p, user).await;
            }

            self.sync_app_root(ctx, &p, true).await?;
        }

        // The node now has the vault values as they were when the job
        // started; a rotation after that keeps the service marked (D-179).
        if p.action == "deploy" {
            self.apps.clear_secrets_changed(p.service_id, ctx.job.created_at).await.map_err(retry)?;

            // The node replaced the adopted container (D-180).
            self.apps.clear_adopted(p.service_id).await.map_err(retry)?;

            let digest = out.get("image_digest").and_then(Value::as_str);
            self.record_in_place(p.service_id, p.server_id, digest).await?;

            // A watched tag compares the registry with what runs now (issue
            // #94). Best effort: the watch falls back to the last answer.
            if let Some(d) = out.get("image_digest").and_then(Value::as_str).filter(|d| d.starts_with("sha256:"))
                && let Err(e) =
                    crate::tag_watch::deployed(self.settings.as_ref(), p.service_id, d, self.clock.now()).await
            {
                tracing::warn!(service = %p.service_id, error = %e, "recording the deployed digest failed");
            }
        }

        let mut state = self.reported_state(p.service_id, &out).await?;
        let mut crash = None;

        // While the copy is watched the node reports what becomes of it, and
        // only once: its first answer must not replace that afterwards.
        if p.action == "deploy" {
            if let Some(first) = state.take() {
                let at = self.clock.now();
                self.update(&p, ctx, |i| {
                    i.state = Some(first);
                    i.observed_at = Some(at);
                })
                .await?;
            }

            crash = self.crash(ctx, &p, &out).await?;
        }

        let release = ctx.state_value("release").and_then(Value::as_str).map(str::to_owned);

        // Also after a crash: this copy is the one the node has now, and the
        // node goes on starting it.
        let at = self.clock.now();
        self.update(&p, ctx, |i| {
            settle(i, &p.action, state, at);

            if p.action == "deploy" {
                i.deployed_release = release;
            }
        })
        .await?;

        crash.map_or(Ok(()), |why| Err(StepError::Fatal(why)))
    }
}

/// Records a successful action on the instance. `reported` is the state the
/// node answered with. Not every answer has one (a container's `follow`
/// segment only carries log lines): the last known state then stays, so
/// reading logs never makes a running instance look stopped (issue #64).
/// Reading status or logs keeps a `drifted` or `stranded` mark: only a
/// change made on the node clears it (D-177).
pub(super) fn settle(
    i: &mut forge_core::model::ServiceInstance,
    action: &str,
    reported: Option<String>,
    at: Timestamp,
) {
    let read = matches!(action, "status" | "logs" | "follow");
    let marked =
        matches!(i.status, forge_core::model::InstanceStatus::Drifted | forge_core::model::InstanceStatus::Stranded);

    if (i.status != forge_core::model::InstanceStatus::Pending || action == "deploy") && !(read && marked) {
        i.status = forge_core::model::InstanceStatus::Deployed;
    }

    if reported.is_some() {
        i.state = reported;
        i.observed_at = Some(at);
    }
}
