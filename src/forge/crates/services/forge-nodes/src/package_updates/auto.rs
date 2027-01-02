//! The automatic pass: refresh vendor data, apply due automatic patches,
//! and ask nodes for their builds. Its decisions are audited as
//! `system:package-updates`.

use std::collections::BTreeMap;
use std::time::Duration;

use forge_catalog::versions::UpdateKind;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::node_jobs::AppliedBy;
use forge_core::{DomainError, DomainResult, EntityRef, InstallationId};
use serde_json::json;
use tokio::sync::watch;

use super::PackageUpdates;
use super::rows::checkable;
use super::schedule::{PlannedCheck, checked_recently, plan, until};
use super::service::auto_patch_key;
use crate::packages::RunAs;

/// How often nodes are asked for their builds.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

impl PackageUpdates {
    /// One pass: refresh vendor data and apply due automatic patches.
    /// Returns when to ask each node for fresh facts (picked up by the next
    /// pass).
    pub async fn pass(&self) -> Vec<PlannedCheck> {
        self.refresh_releases(false).await;

        let all = match self.installations.list_installations(None).await {
            Ok(all) => all,
            Err(e) => {
                tracing::warn!(error = %e, "cannot list installations; skipping this update pass");

                return Vec::new();
            }
        };

        let enabled_by: BTreeMap<String, String> = match self.settings.all_settings().await {
            Ok(all) => all.into_iter().collect(),
            Err(e) => {
                tracing::warn!(error = %e, "cannot read settings; skipping this update pass");

                return Vec::new();
            }
        };

        // A skipped or postponed update is not applied either.
        let notices = match self.notices().await {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!(error = %e, "cannot read update notices; skipping this update pass");

                return Vec::new();
            }
        };

        let now = self.clock.now();
        let mut to_check = Vec::new();

        // A check runs as the principal of the last job, so there must be one.
        for i in all.iter().filter(|i| checkable(i) && i.last_job_id.is_some()) {
            let auto = i.update_policy == forge_core::model::UpdatePolicy::AutoPatch
                && !notices.get(&i.id).zip(i.versions.as_ref()).is_some_and(|(n, v)| n.is_quiet(&v.candidate, now))
                && i.versions
                    .as_ref()
                    .and_then(|v| {
                        forge_catalog::update_kind(forge_catalog::find(&i.package)?, &v.installed, &v.candidate)
                    })
                    .is_some_and(|k| matches!(k, UpdateKind::Patch | UpdateKind::Revision));
            let owner = enabled_by.get(&auto_patch_key(i.id)).and_then(|v| serde_json::from_str::<AppliedBy>(v).ok());

            if auto && owner.is_none() {
                tracing::warn!(installation = %i.id, "auto_patch has no recorded owner: set the update policy again");
            }

            // The person who enabled it must still exist and be enabled.
            let owner = match owner {
                Some(o) if auto => {
                    let forge_core::Principal::User(uid) = &o.principal;

                    match self.users.get_user(*uid).await {
                        Ok(u) if !u.disabled => Some(o),
                        found => {
                            let why = if found.is_ok() { "disabled" } else { "removed" };
                            let ev = AuditEvent::new(
                                "system:package-updates",
                                forge_core::audit_actions::PACKAGE_UPDATE,
                                EntityRef::server(i.server_id),
                                AuditOutcome::Denied,
                            )
                            .in_org(Some(i.workspace_id))
                            .with_details(json!({
                                "package": i.package,
                                "policy": "auto_patch",
                                "on_behalf_of": o.principal.to_string(),
                                "reason": format!("the person who enabled auto_patch was {why}: set the policy again"),
                            }));

                            if let Err(e) = self.audit.record(ev).await {
                                tracing::error!(error = %e, "audit write failed");
                            }

                            None
                        }
                    }
                }
                o => o,
            };

            if auto
                && let Some(owner) = owner
                && let Some(build) = i.versions.as_ref().map(|v| v.candidate.clone())
            {
                let principal = owner.principal;
                let outcome = self
                    .start_update(i, &build, false, RunAs { principal: principal.clone(), context: owner.context })
                    .await;
                let ev = AuditEvent::new(
                    "system:package-updates",
                    forge_core::audit_actions::PACKAGE_UPDATE,
                    EntityRef::server(i.server_id),
                    if outcome.is_ok() { AuditOutcome::Success } else { AuditOutcome::Failure },
                )
                .in_org(Some(i.workspace_id))
                .with_details(json!({
                    "package": i.package,
                    "version": i.version,
                    "to": build,
                    "policy": "auto_patch",
                    "on_behalf_of": principal.to_string(),
                    "error": outcome.err().map(self.error_message),
                }));

                if let Err(e) = self.audit.record(ev).await {
                    tracing::error!(error = %e, "audit write failed");
                }

                continue;
            }

            to_check.push(i);
        }

        plan(to_check.into_iter(), self.clock.now())
    }

    /// Queues the version check of one installation, as the principal of
    /// its last job. Nothing is queued when it was removed or changed state
    /// since it was planned, or was checked within the last hour. Returns
    /// whether a check was queued.
    pub async fn check(&self, id: InstallationId) -> DomainResult<bool> {
        let Some(i) = self.installations.get_installation(id).await?.filter(checkable) else { return Ok(false) };
        let Some(last) = i.last_job_id else { return Ok(false) };
        let job = self.job_records.get_job(last).await?;

        if checked_recently(&job, self.clock.now()) {
            return Ok(false);
        }

        let who = RunAs { principal: job.principal, context: job.context };
        self.packages
            .submit(&i, "versions", None, who)
            .await
            .map_err(|e| DomainError::Internal((self.error_message)(e)))?;

        Ok(true)
    }

    /// Runs the planned checks, each at its time. `false` when `shutdown`
    /// changed first.
    async fn run_checks(&self, checks: Vec<PlannedCheck>, shutdown: &mut watch::Receiver<bool>) -> bool {
        for c in checks {
            tokio::select! {
                () = tokio::time::sleep(until(c.at, self.clock.now())) => {}
                _ = shutdown.changed() => return false,
            }

            if let Err(e) = self.check(c.installation).await {
                tracing::warn!(installation = %c.installation, error = %e, "cannot queue a version check");
            }
        }

        true
    }

    /// The background loop: a pass shortly after start-up, then every six
    /// hours, until `shutdown` changes.
    pub async fn run(&self, mut shutdown: watch::Receiver<bool>) {
        let mut wait = Duration::from_secs(90);

        loop {
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => break,
            }

            let next = self.clock.now().plus(CHECK_EVERY);
            let checks = self.pass().await;

            if !self.run_checks(checks, &mut shutdown).await {
                break;
            }

            wait = until(next, self.clock.now());
        }
    }
}
