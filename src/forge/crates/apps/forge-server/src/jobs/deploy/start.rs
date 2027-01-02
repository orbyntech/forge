//! Starts one copy of a release on a node.

use forge_catalog::deploy::{ArtifactRef, Slot, Target};
use forge_catalog::{AppSpec, Runtime};
use forge_core::deploy::{Deployment, SlotRecord};
use forge_core::model::{InstanceStatus, SlotState};
use forge_jobs::StepError;
use forge_nodes::node_fit::Needs;
use serde_json::{Value, json};

use super::{DEPLOY_WAIT, DeployJob, Done, PROBE_WAIT, Run, Stop, server_of, serving};
use crate::deploy::release_app;

impl DeployJob {
    pub(super) async fn start_one(&self, d: &Deployment, r: &Run<'_>, t: &Target) -> Done {
        let server = server_of(&t.server_id)?;
        let (spec, map) = self.copy_spec(r, t).await?;
        self.runner.runtimes_ready(&spec, server).await?;
        let named = crate::jobs::app::build_spec(&release_app(&r.app, &r.release), None).map_err(Stop::Failed)?;
        self.runner.require_fit(&Needs::of(&named), server, &r.principal).await?;
        let roots = forge_core::stacks::bind_roots(self.runner.files.as_ref(), server).await;

        if let Some(v) = crate::jobs::app::privileged_mounts(&spec, &roots)
            .into_iter()
            .find(|v| !r.payload.privileged_mounts.contains(v))
        {
            return Err(Stop::Failed(format!(
                "volume `{v}` is outside the app folder and the approved file roots; it needs stack.privileged \
                 (an administrator with MFA): deploy again as one"
            )));
        }

        // A new side-by-side slot takes no traffic until a route step moves
        // it there; a copy replaced in place keeps what it had, and one that
        // never ran (a first release) serves at once.
        let before = self.slot_row(r.app.id, server, t.slot).await?;
        let weight = match &before {
            Some(row) => row.weight,
            None if t.slot.is_none() => 100,
            None => 0,
        };

        let mut row = SlotRecord {
            service_id: r.app.id,
            server_id: server,
            slot: Slot::name(t.slot).to_owned(),
            release_number: r.release.number,
            weight,
            state: SlotState::Starting,
            ports: json!(map.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>()),
            updated_at: self.clock.now(),
        };
        self.deploys.put_slot(&row).await?;
        self.set_instance(r.app.id, server, |i| {
            i.status = InstanceStatus::Deploying;
            i.last_error = None;
        })
        .await?;
        self.event(d.id, "info", Some(server), format!("starting release {} on {}", r.release.number, r.copy(t))).await;

        let wait = self.runner.wait_with_stop(&r.app, server, "deploy", DEPLOY_WAIT).await?;

        let out = match self.runner.send(&r.principal, r.app.workspace_id, server, "deploy", &spec, wait).await {
            Ok(o) => o,
            Err(e) => {
                let msg = match &e {
                    StepError::Retryable(m) | StepError::Fatal(m) => m.clone(),
                };

                if matches!(e, StepError::Fatal(_)) && self.old_copy_runs(r, &spec, &row).await {
                    self.keep_old_copy(d, r, before.filter(|b| b.release_number != row.release_number), t).await?;
                    return Err(e.into());
                }

                row.state = SlotState::Failed;
                self.deploys.put_slot(&row).await?;
                self.record_start_failure(r.app.id, &row, &msg).await?;

                return Err(e.into());
            }
        };

        // A tag resolves to a digest on the first node; the rest pull that.
        if let Ok(ArtifactRef::Image { image, digest: None }) =
            serde_json::from_value::<ArtifactRef>(self.fresh_release(r).await?.artifact)
            && let Some(dg) = out.get("image_digest").and_then(Value::as_str).filter(|d| d.starts_with("sha256:"))
        {
            let pinned = ArtifactRef::Image { image, digest: Some(dg.to_owned()) };
            self.releases
                .set_release_artifact(
                    r.release.id,
                    &serde_json::to_value(&pinned).map_err(|e| Stop::Failed(e.to_string()))?,
                )
                .await?;
            self.event(d.id, "info", Some(server), format!("pinned the image to {dg}")).await;
        }

        row.state = SlotState::Started;
        row.updated_at = self.clock.now();
        self.deploys.put_slot(&row).await?;

        // Next to a copy that serves, the instance keeps that copy's state.
        let beside = self.serves_beside(r.app.id, &row).await?;
        let state = out.get("state").and_then(Value::as_str).map(str::to_owned).filter(|_| !beside);
        let at = self.clock.now();
        self.set_instance(r.app.id, server, |i| {
            i.status = InstanceStatus::Deployed;

            if state.is_some() {
                i.state = state;
                i.observed_at = Some(at);
            }

            if row.weight > 0 {
                serving::serves(i, r.release.number, r.job);
            }
        })
        .await?;
        self.runner.ensure_app_root(&r.principal, &release_app(&r.app, &r.release), server).await?;

        Ok(())
    }

    /// After the node refused to replace a copy in place: whether the old
    /// one still runs, as when the new image cannot be downloaded. A new
    /// container that does not start is removed again, so one that runs is
    /// the old one. Without an answer: no.
    async fn old_copy_runs(&self, r: &Run<'_>, spec: &AppSpec, row: &SlotRecord) -> bool {
        if row.weight == 0 || spec.runtime != Runtime::Container {
            return false;
        }

        let asked = self.runner.send(&r.principal, r.app.workspace_id, row.server_id, "status", spec, PROBE_WAIT).await;

        asked.is_ok_and(|out| out["state"] == "running")
    }

    /// Puts the copy that still runs back on record as it was, so that the
    /// service stays deployed and nothing is rolled back.
    async fn keep_old_copy(&self, d: &Deployment, r: &Run<'_>, before: Option<SlotRecord>, t: &Target) -> Done {
        let server = server_of(&t.server_id)?;
        let old = before.unwrap_or_else(|| SlotRecord {
            slot: Slot::name(t.slot).to_owned(),
            ..self.unslotted_row(d, r.app.id, server)
        });
        self.deploys.put_slot(&old).await?;
        self.set_instance(r.app.id, server, |i| {
            i.status = InstanceStatus::Deployed;
            i.last_error = None;
        })
        .await?;
        self.event(d.id, "info", Some(server), format!("the copy on {} was not touched and still runs", r.copy(t)))
            .await;

        Ok(())
    }
}
