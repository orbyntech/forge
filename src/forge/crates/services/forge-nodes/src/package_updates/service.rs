//! The package-updates service: upgrading to a node's candidate build, the
//! update policy, and the automatic pass (see `auto`).

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_catalog::versions::classify;
use forge_core::model::{Installation, Job, UpdatePolicy};
use forge_core::node_jobs::AppliedBy;
use forge_core::ports::{AuditRecorder, InstallationRepository, JobRepository, SettingsRepository, UserRepository};
use forge_core::{Clock, DomainError, InstallationId};

use crate::error::{NodesError, NodesResult};
use crate::packages::{Packages, RunAs};

/// The package-updates use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct PackageUpdates {
    pub installations: Arc<dyn InstallationRepository>,
    /// Who enabled `auto_patch` on each installation.
    pub settings: Arc<dyn SettingsRepository>,
    /// The person an automatic update runs as must still be enabled.
    pub users: Arc<dyn UserRepository>,
    /// Each installation's last job, whose principal checks its builds.
    pub job_records: Arc<dyn JobRepository>,
    pub packages: Arc<Packages>,
    /// Records the automatic updates and their refusals.
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    /// The text the API would answer an error with, for the audit log.
    pub error_message: fn(NodesError) -> String,
}

impl PackageUpdates {
    /// Pins `build` (which must be the node's reported candidate) and queues
    /// the upgrade; a retry installs the same build.
    pub async fn start_update(&self, inst: &Installation, build: &str, who: RunAs) -> NodesResult<Job> {
        forge_catalog::validate(&inst.package, &inst.version, "upgrade", &BTreeMap::new())
            .map_err(NodesError::BadRequest)?;

        if !forge_catalog::versions::valid_build(build) {
            return Err(NodesError::bad_request("invalid build"));
        }

        let Some(v) = inst.versions.as_ref() else {
            return Err(DomainError::Conflict("check for updates first".into()).into());
        };

        if v.candidate != build {
            return Err(DomainError::Conflict(format!(
                "{} offers {} on this node, not {build}; check for updates again",
                v.package,
                if v.candidate.is_empty() { "nothing" } else { &v.candidate }
            ))
            .into());
        }

        if classify(&v.installed, build).is_none() {
            return Err(
                DomainError::Conflict(format!("{build} is not newer than the installed {}", v.installed)).into()
            );
        }

        if inst.status.as_str().ends_with("ing") {
            return Err(
                DomainError::Conflict(format!("{} is {}; wait for it to finish", inst.package, inst.status)).into()
            );
        }

        let mut busy = inst.clone();
        busy.status = forge_core::model::InstallationStatus::Updating;
        busy.updated_at = self.clock.now();
        self.installations.put_installation(&busy).await?;

        self.packages.submit(inst, "upgrade", Some(build), who).await
    }

    /// Sets an installation's update policy (`notify` or `auto_patch`).
    /// Enabling `auto_patch` records `who`, whom automatic updates run as.
    ///
    /// Not atomic: the owner setting is written first, so a failure leaves
    /// the policy unchanged and a retry writes both.
    pub async fn set_policy(&self, inst: &mut Installation, policy: &str, who: RunAs) -> NodesResult<()> {
        if policy == "auto_patch" {
            let by = AppliedBy { principal: who.principal, context: who.context, at: self.clock.now() };
            let v = serde_json::to_string(&by).map_err(DomainError::internal)?;
            self.settings.put_setting(&auto_patch_key(inst.id), &v, self.clock.now()).await?;
        } else {
            self.settings.delete_setting(&auto_patch_key(inst.id)).await?;
        }

        inst.update_policy = UpdatePolicy::from_name(policy);
        inst.updated_at = self.clock.now();
        self.installations.put_installation(inst).await?;

        Ok(())
    }
}

/// Checks a requested update policy.
pub fn check_policy(policy: &str) -> NodesResult<()> {
    if !matches!(policy, "notify" | "auto_patch") {
        return Err(NodesError::bad_request("update_policy must be `notify` or `auto_patch`"));
    }

    Ok(())
}

/// Setting that records who turned `auto_patch` on for an installation:
/// automatic updates run as that person (with their current roles), never
/// as whoever happened to run the installation's last job (#13 inventory).
pub(super) fn auto_patch_key(id: InstallationId) -> String {
    format!("packages.auto_patch_by.{id}")
}
