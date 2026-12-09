//! The automatic pass: refresh vendor data, apply due automatic patches,
//! and ask nodes for their builds. Its decisions are audited as
//! `system:package-updates`.

use std::collections::BTreeMap;
use std::time::Duration;

use forge_catalog::versions::{UpdateKind, classify};
use forge_core::EntityRef;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::node_jobs::AppliedBy;
use serde_json::json;
use tokio::sync::watch;

use super::PackageUpdates;
use super::rows::checkable;
use super::service::auto_patch_key;
use crate::packages::RunAs;

/// How often nodes are asked for their builds.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

impl PackageUpdates {
    /// One pass: refresh vendor data, apply due automatic patches, then ask every
    /// node for fresh facts (picked up by the next pass).
    pub async fn pass(&self) {
        self.refresh_releases(false).await;
        let Ok(all) = self.installations.list_installations(None).await else { return };

        let enabled_by: BTreeMap<String, String> = match self.settings.all_settings().await {
            Ok(all) => all.into_iter().collect(),
            Err(e) => {
                tracing::warn!(error = %e, "cannot read settings; skipping this update pass");

                return;
            }
        };

        for i in all.iter().filter(|i| checkable(i)) {
            let Some(last) = i.last_job_id else { continue };
            let Ok(job) = self.job_records.get_job(last).await else { continue };
            let (principal, context) = (job.principal.clone(), job.context);
            let auto = i.update_policy == forge_core::model::UpdatePolicy::AutoPatch
                && i.versions
                    .as_ref()
                    .and_then(|v| classify(&v.installed, &v.candidate))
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
                let outcome =
                    self.start_update(i, &build, RunAs { principal: principal.clone(), context: owner.context }).await;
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

            if let Err(e) = self.packages.submit(i, "versions", None, RunAs { principal, context }).await {
                tracing::warn!(installation = %i.id, error = %(self.error_message)(e), "cannot queue a version check");
            }
        }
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
            self.pass().await;
            wait = CHECK_EVERY;
        }
    }
}
