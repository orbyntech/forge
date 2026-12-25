//! Nodes a release no longer runs on: traffic leaves them first, then the
//! service is removed there (D-308).

use std::time::Duration;

use forge_core::ServerId;
use forge_core::deploy::{Deployment, SlotRecord};
use forge_core::model::Service;
use forge_jobs::{StepContext, StepError};

use super::{DeployJob, Done, Payload, stop_error};
use crate::service_jobs::{AppActionRequest, app_action_job};

impl DeployJob {
    /// Takes the nodes in `p.remove` out of every endpoint, gives open
    /// requests `drain_secs` to finish and queues the removal on each node.
    pub(super) async fn remove_dropped(
        &self,
        ctx: &StepContext,
        d: &Deployment,
        app: &Service,
        p: &Payload,
        drain_secs: u64,
    ) -> Result<(), StepError> {
        if p.remove.is_empty() {
            return Ok(());
        }

        self.drain_nodes(d, app, &p.remove, drain_secs).await.map_err(stop_error)?;
        let Some(engine) = self.engine.get() else { return Ok(()) };

        for server in &p.remove {
            let job = engine
                .submit(app_action_job(AppActionRequest {
                    app,
                    server: *server,
                    action: "remove",
                    tail: 0,
                    cursor: "",
                    privileged_mounts: &[],
                    principal: ctx.job.principal.clone(),
                    context: ctx.job.context,
                    idempotency_key: None,
                    pinned_digest: None,
                }))
                .await;

            let line = match job {
                Ok(j) => format!(
                    "removing the service from {} (job {})",
                    p.names.get(&server.to_string()).cloned().unwrap_or_else(|| server.to_string()),
                    j.id
                ),
                Err(e) => format!("could not remove the service from {server}: {e}"),
            };

            self.event(d.id, "info", Some(*server), line).await;
        }

        Ok(())
    }

    /// Puts every copy on `nodes` at 0% and re-applies the endpoints. An
    /// edge that cannot be reached does not undo a release that is live: it
    /// is logged, and the removal goes on.
    async fn drain_nodes(&self, d: &Deployment, app: &Service, nodes: &[ServerId], secs: u64) -> Done {
        let rows = self.deploys.list_slots(app.id).await?;

        for server in nodes {
            let mut copies: Vec<SlotRecord> = rows.iter().filter(|s| s.server_id == *server).cloned().collect();

            // Without a row the endpoint would go on using the service port.
            if copies.is_empty() {
                copies.push(self.unslotted_row(d, app.id, *server));
            }

            for mut row in copies {
                row.weight = 0;
                row.updated_at = self.clock.now();
                self.deploys.put_slot(&row).await?;
            }
        }

        match self.effects()?.reapply_endpoints(app.id).await {
            // No endpoint used them: nothing to wait for.
            Ok(applied) if applied.is_empty() => {}
            Ok(_) => tokio::time::sleep(Duration::from_secs(secs)).await,
            Err(e) => {
                let line = format!("could not take the removed nodes out of the endpoints: {e}");
                self.event(d.id, "warn", None, line).await;
            }
        }

        Ok(())
    }
}
