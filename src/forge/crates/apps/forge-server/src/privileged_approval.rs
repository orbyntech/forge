//! Earlier approvals of a service's privileged settings (issue #83, D-190).
//!
//! A deploy whose privileged settings (host mounts outside the service's
//! folder and approved roots, added capabilities, devices, sysctls) an
//! administrator approved with MFA is recorded per instance. A later deploy
//! through a webhook, whose caller can never have MFA, may reuse that
//! approval when it needs nothing beyond what was approved: its job then
//! runs with the approving deploy's principal and context, as the service
//! reconciler already does for restarts (D-177). Anything new still needs a
//! fresh approval.

use forge_core::model::Job;
use forge_core::ports::{JobRepository, SettingsRepository};
use forge_core::{AuthzContext, DomainResult, JobId, Principal, ServerId, ServiceId, Timestamp};
use serde_json::Value;

use crate::service_jobs::APP_ACTION_KIND;

/// Settings key prefix: `service.privileged_approval.<service>.<node>` holds
/// the id of the approving deploy job.
const KEY_PREFIX: &str = "service.privileged_approval.";

fn key(service: ServiceId, server: ServerId) -> String {
    format!("{KEY_PREFIX}{service}.{server}")
}

/// Who answers for a deploy's privileged settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The approving deploy job.
    pub job: JobId,
    pub principal: Principal,
    pub context: AuthzContext,
}

/// Records `job` as the approval of `service`'s privileged settings on
/// `server`. Called after a deploy whose submitter held `stack.privileged`.
pub async fn record(
    settings: &dyn SettingsRepository,
    service: ServiceId,
    server: ServerId,
    job: JobId,
    now: Timestamp,
) -> DomainResult<()> {
    settings.put_setting(&key(service, server), &job.to_string(), now).await
}

/// Forgets the approvals of `service` (it was deleted).
pub async fn forget(settings: &dyn SettingsRepository, service: ServiceId) -> DomainResult<()> {
    let prefix = format!("{KEY_PREFIX}{service}.");

    for (k, _) in settings.all_settings().await?.into_iter().filter(|(k, _)| k.starts_with(&prefix)) {
        settings.delete_setting(&k).await?;
    }

    Ok(())
}

/// The recorded approval for `service` on `server` when it covers every
/// one of `needed`; `None` otherwise (none recorded, or something new).
pub async fn covering(
    settings: &dyn SettingsRepository,
    jobs: &dyn JobRepository,
    service: ServiceId,
    server: ServerId,
    needed: &[String],
) -> DomainResult<Option<Approval>> {
    let k = key(service, server);
    let Some(id) = settings.all_settings().await?.into_iter().find(|(x, _)| *x == k).map(|(_, v)| v) else {
        return Ok(None);
    };

    // A value that is not a job id was not written by `record`: no approval.
    let Ok(id) = id.parse::<JobId>() else { return Ok(None) };

    // The job may have been pruned since: then there is nothing to reuse.
    let Ok(job) = jobs.get_job(id).await else { return Ok(None) };

    Ok(covers(&job, service, server, needed).then(|| Approval {
        job: job.id,
        principal: job.principal.clone(),
        context: job.context.clone(),
    }))
}

/// Whether `job` is an MFA-approved deploy of `service` on `server` whose
/// privileged settings include all of `needed`.
fn covers(job: &Job, service: ServiceId, server: ServerId, needed: &[String]) -> bool {
    let p = &job.payload;
    let approved: Vec<&str> =
        p["privileged_mounts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();

    job.kind == APP_ACTION_KIND
        && job.context.mfa
        && p["action"] == "deploy"
        && p["service_id"] == service.to_string()
        && p["server_id"] == server.to_string()
        && needed.iter().all(|n| approved.contains(&n.as_str()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: test fixtures
mod tests {
    use forge_core::model::JobStatus;
    use forge_core::{EntityKind, EntityRef, UserId};
    use serde_json::json;

    use super::*;

    fn job(service: ServiceId, server: ServerId, mfa: bool, mounts: &[&str]) -> Job {
        Job {
            id: JobId::new(),
            kind: APP_ACTION_KIND.into(),
            workspace_id: None,
            resource: EntityRef::new(EntityKind::Service, service),
            principal: Principal::User(UserId::new()),
            context: AuthzContext { mfa },
            idempotency_key: None,
            payload: json!({
                "service_id": service, "server_id": server, "action": "deploy", "privileged_mounts": mounts,
            }),
            state: json!({}),
            status: JobStatus::Succeeded,
            current_step: 2,
            attempts: 1,
            max_attempts: 2,
            next_run_at: Timestamp(0),
            lease_owner: None,
            lease_expires_at: None,
            lease_token: 0,
            last_error: None,
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        }
    }

    #[test]
    fn only_an_mfa_deploy_with_the_same_settings_covers() {
        let (svc, node) = (ServiceId::new(), ServerId::new());
        let certs = "/etc/letsencrypt:/certs:ro".to_owned();
        let data = "/home/app/data:/data".to_owned();
        let approved = job(svc, node, true, &[&certs, &data]);

        assert!(covers(&approved, svc, node, &[certs.clone()]), "a subset is covered");
        assert!(covers(&approved, svc, node, &[certs.clone(), data.clone()]));
        assert!(!covers(&approved, svc, node, &["/srv/other:/o".into()]), "a new mount is not");
        assert!(!covers(&approved, svc, ServerId::new(), &[certs.clone()]), "another node is not");
        assert!(!covers(&approved, ServiceId::new(), node, &[certs.clone()]), "another service is not");
        assert!(!covers(&job(svc, node, false, &[&certs]), svc, node, &[certs.clone()]), "no MFA, no approval");

        let mut restart = approved.clone();
        restart.payload["action"] = json!("restart");
        assert!(!covers(&restart, svc, node, &[certs]), "only a deploy approves");
    }
}
