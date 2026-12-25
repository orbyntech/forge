//! What an in-place deploy leaves on record about the copy it replaced
//! (D-313): the release it still runs, if any, and its ports now.

use forge_catalog::AppSpec;
use forge_catalog::deploy::{ArtifactRef, Slot};
use forge_core::deploy::{Release, SlotRecord, serving};
use forge_core::model::Service;
use forge_core::{DomainResult, ServerId, ServiceId};
use forge_jobs::StepError;
use serde_json::Value;

use super::AppJob;

/// The release number of a copy that no release describes.
const NO_RELEASE: i64 = 0;

fn retry(e: impl std::fmt::Display) -> StepError {
    StepError::Retryable(e.to_string())
}

/// Whether `app` is still defined as `release` deployed it.
fn still_is(app: &Service, release: &Release) -> bool {
    let mut released = release.spec.clone();
    crate::service_spec::keep_server_settings(app, &mut released);

    released == app.spec && release.env == app.env
}

/// Whether `digest`, which the node pulled, is the image `release` pinned.
fn same_image(release: &Release, digest: Option<&str>) -> bool {
    match serde_json::from_value::<ArtifactRef>(release.artifact.clone()) {
        Ok(ArtifactRef::Image { digest: Some(pinned), .. }) => digest.is_none_or(|d| d == pinned),
        _ => true,
    }
}

impl AppJob {
    /// The release that serves on `server`, when `app` is still defined as
    /// it was: a redeploy of it is that release again.
    pub(super) async fn unchanged_release(&self, app: &Service, server: ServerId) -> DomainResult<Option<Release>> {
        let rows = self.deploys.list_slots(app.id).await?;
        let Some(row) = serving(&rows, server) else { return Ok(None) };
        let release = self.releases.release_by_number(app.id, row.release_number).await?;

        Ok(release.filter(|r| still_is(app, r)))
    }

    /// Updates the record of the serving copy on `server` after a deploy
    /// replaced it. Without a record (never released) there is nothing to do.
    pub(super) async fn record_in_place(
        &self,
        service: ServiceId,
        server: ServerId,
        digest: Option<&str>,
    ) -> Result<(), StepError> {
        let rows = self.deploys.list_slots(service).await.map_err(retry)?;
        let Some(row) = serving(&rows, server) else { return Ok(()) };
        let Some(app) = self.apps.get_service(service).await.map_err(retry)? else { return Ok(()) };

        let release = self.unchanged_release(&app, server).await.map_err(retry)?.filter(|r| same_image(r, digest));
        let mut spec: AppSpec = super::app::build_spec(&app, None).map_err(StepError::Fatal)?;

        // The definition may publish other ports than the release did.
        let ports: Value = match Slot::parse(&row.slot) {
            Some(slot) => {
                let map = self.into_slot(&mut spec, service, slot).await?;
                map.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect::<serde_json::Map<_, _>>().into()
            }
            None => Value::Object(serde_json::Map::new()),
        };

        let next = SlotRecord {
            release_number: release.map_or(NO_RELEASE, |r| r.number),
            ports,
            updated_at: self.clock.now(),
            ..row.clone()
        };

        self.deploys.put_slot(&next).await.map_err(retry)
    }
}
