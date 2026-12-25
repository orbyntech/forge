//! What a side-by-side rollout leaves on record about the copy that serves:
//! its slot row, and the instance's status and release (D-308).

use forge_catalog::deploy::{ArtifactRef, Plan, Slot, Step};
use forge_core::deploy::{Deployment, Release, SlotRecord, serving};
use forge_core::model::{InstanceDesired, InstanceStatus, ServiceInstance, SlotState};
use forge_core::{DomainResult, JobId, ServerId, ServiceId};
use serde_json::json;

use super::{DeployJob, Done, Run, server_of};

/// Records on `i` that `release` serves, put there by `job`: the release the
/// node's reports are compared with, and, as an ordinary deploy does, that
/// the service is meant to run and as whom the reconciler may restart it.
pub(super) fn serves(i: &mut ServiceInstance, release: i64, job: JobId) {
    i.deployed_release = Some(release.to_string());
    i.desired = InstanceDesired::Running;
    i.last_job_id = Some(job);
}

impl DeployJob {
    /// Records the unslotted copies this plan replaces, before a new copy
    /// starts next to them. Until a service's first side-by-side rollout
    /// they have no row; an endpoint applied while only the new copy (0% of
    /// the traffic) had one would lose its working upstream.
    pub(super) async fn record_replaced(&self, d: &Deployment, r: &Run<'_>, plan: &Plan) -> Done {
        if !plan.slotted {
            return Ok(());
        }

        let rows = self.deploys.list_slots(r.app.id).await?;
        let mut replaced = Vec::new();

        for step in &plan.steps {
            if let Step::Stop { targets } = step {
                for t in targets.iter().filter(|t| t.slot.is_none()) {
                    replaced.push(server_of(&t.server_id)?);
                }
            }
        }

        for server in replaced {
            if rows.iter().any(|s| s.server_id == server && s.slot == Slot::name(None)) {
                continue;
            }

            self.deploys.put_slot(&self.unslotted_row(d, r.app.id, server)).await?;
        }

        Ok(())
    }

    /// The row of the single instance a service had before its first
    /// rollout: it serves on the service's own ports.
    pub(super) fn unslotted_row(&self, d: &Deployment, app: ServiceId, server: ServerId) -> SlotRecord {
        SlotRecord {
            service_id: app,
            server_id: server,
            slot: Slot::name(None).to_owned(),
            release_number: d.from_release,
            weight: 100,
            state: SlotState::Ready,
            ports: json!({}),
            updated_at: self.clock.now(),
        }
    }

    /// Records the release that serves on `server` as the deployed one
    /// ([`serves`]).
    pub(super) async fn record_serving(&self, r: &Run<'_>, server: ServerId, rows: &[SlotRecord]) -> Done {
        let Some(release) = serving(rows, server).filter(|s| s.weight > 0).map(|s| s.release_number) else {
            return Ok(());
        };

        // 0: the copy is older than the service's first release.
        if release == 0 {
            return Ok(());
        }

        self.set_instance(r.app.id, server, |i| {
            serves(i, release, r.job);

            if i.status == InstanceStatus::Drifted {
                i.status = InstanceStatus::Deployed;
            }
        })
        .await
    }

    /// Tells the service's watched tag which image a release that is live
    /// runs, so it does not deploy the same one again.
    pub(super) async fn record_digest(&self, release: &Release) -> DomainResult<()> {
        // The first node to pull it pinned the digest.
        let now = self.releases.get_release(release.id).await?;
        let artifact = now.as_ref().unwrap_or(release).artifact.clone();

        match serde_json::from_value(artifact) {
            Ok(ArtifactRef::Image { digest: Some(d), .. }) => {
                let settings = self.runner.settings.as_ref();
                crate::tag_watch::deployed(settings, release.service_id, &d, self.clock.now()).await
            }
            _ => Ok(()),
        }
    }

    /// Records a copy that could not be started. Next to a copy that still
    /// serves, the instance stays deployed: the service runs, and its
    /// reconciler must keep it running. The deployment carries the error.
    pub(super) async fn record_start_failure(&self, app: ServiceId, row: &SlotRecord, why: &str) -> Done {
        let beside = self.serves_beside(app, row).await?;

        self.set_instance(app, row.server_id, |i| {
            if beside {
                i.status = InstanceStatus::Deployed;
                i.last_error = None;
            } else {
                i.status = InstanceStatus::Failed;
                i.last_error = Some(why.to_owned());
            }
        })
        .await
    }

    /// Whether another copy takes traffic on the node of `row`.
    pub(super) async fn serves_beside(&self, app: ServiceId, row: &SlotRecord) -> Done<bool> {
        let rows = self.deploys.list_slots(app).await?;

        Ok(rows.iter().any(|s| s.server_id == row.server_id && s.slot != row.slot && s.weight > 0))
    }
}
