//! The package-updates service: upgrading to a node's candidate build, the
//! update policy, and the automatic pass (see `auto`).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use forge_api_types::package::NoticeChange;
use forge_catalog::versions::UpdateKind;
use forge_catalog::{Package, ROLLBACK, can_go_back, major_is_migration, update_kind};
use forge_core::model::{Installation, Job, UpdatePolicy};
use forge_core::node_jobs::AppliedBy;
use forge_core::package_versions::{PackageVersionRepository, UpdateNotice};
use forge_core::ports::{AuditRecorder, InstallationRepository, JobRepository, SettingsRepository, UserRepository};
use forge_core::{Clock, DomainError, DomainResult, InstallationId};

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
    /// The stored version lists, and what people decided about updates.
    pub versions: Arc<dyn PackageVersionRepository>,
    /// Records the automatic updates and their refusals.
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    /// The text the API would answer an error with, for the audit log.
    pub error_message: fn(NodesError) -> String,
}

impl PackageUpdates {
    /// Pins `build` and queues the upgrade; a retry installs the same
    /// build. It must be the candidate the node reported or a newer one of
    /// its stored list. A new major version of a package that keeps data
    /// needs `accept_major`: its data is converted and cannot go back.
    pub async fn start_update(
        &self,
        inst: &Installation,
        build: &str,
        accept_major: bool,
        who: RunAs,
    ) -> NodesResult<Job> {
        let pkg = checked(inst, "upgrade", build)?;

        let Some(v) = inst.versions.as_ref() else {
            return Err(conflict("check for updates first"));
        };

        if v.candidate != build && !self.is_listed(inst, pkg, build).await? {
            return Err(conflict(format!(
                "{} offers {} on this node, not {build}; check for updates again",
                v.package,
                if v.candidate.is_empty() { "nothing" } else { &v.candidate }
            )));
        }

        match update_kind(pkg, &v.installed, build) {
            None => return Err(conflict(format!("{build} is not newer than the installed {}", v.installed))),
            Some(UpdateKind::Major) if major_is_migration(pkg) && !accept_major => {
                return Err(conflict(format!(
                    "{build} is a new major version of {}: it converts the data, and there is no way back without a \
                     backup. Read the release notes, back up, then confirm the major version",
                    pkg.name
                )));
            }
            Some(_) => {}
        }

        self.container_needs_new_agent(inst, pkg).await?;
        idle(inst)?;

        // Not atomic: a failure after this line leaves a way back to the
        // version that still runs, which is harmless.
        let mut notice = self.notice(inst.id).await?;
        notice.previous = can_go_back(pkg).then(|| v.installed.clone());
        notice.snoozed_until = None;
        self.versions.put_update_notice(&notice).await?;

        self.queue(inst, "upgrade", build, who).await
    }

    /// Goes back to the build before the last update, for packages whose
    /// data an older version can read. Returns that build and the job.
    pub async fn go_back(&self, inst: &Installation, who: RunAs) -> NodesResult<(String, Job)> {
        let mut notice = self.notice(inst.id).await?;

        let Some(build) = notice.previous.clone() else {
            return Err(conflict("there is no earlier version to go back to"));
        };

        checked(inst, ROLLBACK, &build)?;

        if !self.packages.versions.supported_by_agent(inst.server_id).await? {
            return Err(conflict("the agent on this node is too old to go back to a version: update it first"));
        }

        idle(inst)?;

        // The version somebody just left is not offered again.
        notice.skipped = inst.versions.as_ref().map(|v| v.installed.clone());
        notice.previous = None;
        self.versions.put_update_notice(&notice).await?;
        let job = self.queue(inst, ROLLBACK, &build, who).await?;

        Ok((build, job))
    }

    /// Skips the offered update, puts it off, or shows it again.
    pub async fn set_notice(&self, inst: &Installation, change: &NoticeChange) -> NodesResult<UpdateNotice> {
        let mut notice = self.notice(inst.id).await?;

        match change {
            NoticeChange::Skip { build } => {
                if inst.versions.as_ref().is_none_or(|v| v.candidate != *build) {
                    return Err(conflict(format!("{build} is not the update offered now")));
                }

                notice.skipped = Some(build.clone());
            }
            NoticeChange::RemindLater { days } => {
                if !(1..=90).contains(days) {
                    return Err(NodesError::bad_request("days must be between 1 and 90"));
                }

                notice.snoozed_until = Some(self.clock.now().plus(Duration::from_secs(u64::from(*days) * 24 * 3600)));
            }
            NoticeChange::Show => {
                notice.skipped = None;
                notice.snoozed_until = None;
            }
        }

        self.versions.put_update_notice(&notice).await?;

        Ok(notice)
    }

    /// What was decided about each installation's updates.
    pub async fn notices(&self) -> DomainResult<BTreeMap<InstallationId, UpdateNotice>> {
        Ok(self.versions.update_notices().await?.into_iter().map(|n| (n.installation_id, n)).collect())
    }

    async fn notice(&self, id: InstallationId) -> DomainResult<UpdateNotice> {
        Ok(self.notices().await?.remove(&id).unwrap_or_else(|| UpdateNotice::new(id)))
    }

    /// Whether `build` is in the stored list of the installation's channel.
    async fn is_listed(&self, inst: &Installation, pkg: &Package, build: &str) -> DomainResult<bool> {
        if !pkg.image.is_empty() {
            let tags = self.versions.image_tags(pkg.image).await?;

            return Ok(tags.is_some_and(|t| t.tags.iter().any(|x| x.name == build)));
        }

        let lists = self.versions.node_builds(Some(pkg.id)).await?;

        Ok(lists
            .iter()
            .any(|l| l.server_id == inst.server_id && l.channel == inst.version && l.builds.iter().any(|b| b == build)))
    }

    /// Older agents ignore the version of a container package.
    async fn container_needs_new_agent(&self, inst: &Installation, pkg: &Package) -> NodesResult<()> {
        if pkg.image.is_empty() || self.packages.versions.supported_by_agent(inst.server_id).await? {
            return Ok(());
        }

        Err(conflict(format!("the agent on this node is too old to update {}: update the agent first", pkg.name)))
    }

    /// Shows the installation as updating and submits its job.
    async fn queue(&self, inst: &Installation, action: &str, build: &str, who: RunAs) -> NodesResult<Job> {
        let mut busy = inst.clone();
        busy.status = forge_core::model::InstallationStatus::Updating;
        busy.updated_at = self.clock.now();
        self.installations.put_installation(&busy).await?;

        self.packages.submit(inst, action, Some(build), who).await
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

fn conflict(message: impl Into<String>) -> NodesError {
    DomainError::Conflict(message.into()).into()
}

/// Checks that `build` can be the version of `inst` after `action`.
fn checked(inst: &Installation, action: &str, build: &str) -> NodesResult<&'static Package> {
    let params = BTreeMap::from([(forge_catalog::BUILD_PARAM.to_owned(), build.to_owned())]);

    forge_catalog::validate(&inst.package, &inst.version, action, &params)
        .map(|v| v.package)
        .map_err(NodesError::BadRequest)
}

/// Refuses while another job runs on the installation.
fn idle(inst: &Installation) -> NodesResult<()> {
    if inst.status.as_str().ends_with("ing") {
        return Err(conflict(format!("{} is {}; wait for it to finish", inst.package, inst.status)));
    }

    Ok(())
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
