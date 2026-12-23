//! The `app.action` job for one service instance, built in one place for
//! the API and the service reconciler (D-177).

use forge_core::model::{Job, NewJob, Service};
use forge_core::{AuthzContext, EntityKind, EntityRef, JobId, Principal, ServerId, ServiceId};
use serde::Deserialize;
use serde_json::json;

/// Job kind of an action on a service instance.
pub const APP_ACTION_KIND: &str = "app.action";

/// One action on one instance of a service.
#[derive(Debug, Clone)]
pub struct AppActionRequest<'a> {
    pub app: &'a Service,
    pub server: ServerId,
    /// `deploy`, `start`, `stop`, `restart`, `remove`, `prepare`, `status`,
    /// `logs` or `follow`.
    pub action: &'a str,
    pub tail: u32,
    /// `follow`: where the previous segment stopped.
    pub cursor: &'a str,
    /// Volumes outside the app folder and approved roots the submitter was
    /// authorized for (`stack.privileged`).
    pub privileged_mounts: &'a [String],
    pub principal: Principal,
    pub context: AuthzContext,
    pub idempotency_key: Option<String>,
    /// `deploy` by a tag watch: the digest its check read, so every node
    /// runs `image@digest` rather than whatever the tag points at later.
    pub pinned_digest: Option<&'a str>,
}

/// The job for `req`. Its resource is the service itself, so a grant on one
/// service is enough (#13); privileged mounts need `stack.privileged`, held
/// per environment, so those jobs stay on the environment.
#[must_use]
pub fn app_action_job(req: AppActionRequest<'_>) -> NewJob {
    let resource = if req.privileged_mounts.is_empty() {
        EntityRef::new(EntityKind::Service, req.app.id)
    } else {
        EntityRef::new(EntityKind::Environment, req.app.environment_id)
    };

    NewJob {
        kind: APP_ACTION_KIND.into(),
        workspace_id: Some(req.app.workspace_id),
        resource,
        principal: req.principal,
        context: req.context,
        idempotency_key: req.idempotency_key,
        payload: json!({
            "service_id": req.app.id,
            "server_id": req.server,
            "action": req.action,
            "tail": req.tail,
            "cursor": req.cursor,
            "privileged_mounts": req.privileged_mounts,
            "pinned_digest": req.pinned_digest,
        }),
        max_attempts: 2,
    }
}

/// The service and action an [`app_action_job`] payload names.
#[derive(Deserialize)]
struct ActionOf {
    service_id: ServiceId,
    action: String,
}

/// The deploys among `jobs`, one entry per service that got at least one
/// `deploy` job, with all of that service's jobs (a move's `remove` jobs
/// too) in the order given. Services that only lose nodes or are removed
/// are left out: nothing was deployed.
#[must_use]
pub fn deploys_by_service(jobs: &[Job]) -> Vec<(ServiceId, Vec<JobId>)> {
    let mut out: Vec<(ServiceId, Vec<JobId>, bool)> = Vec::new();

    for j in jobs.iter().filter(|j| j.kind == APP_ACTION_KIND) {
        // Every app.action payload is built by `app_action_job`, so it
        // always decodes; a job that does not is no deploy to record.
        let Ok(a) = serde_json::from_value::<ActionOf>(j.payload.clone()) else { continue };
        let deploy = a.action == "deploy";

        match out.iter_mut().find(|(s, _, _)| *s == a.service_id) {
            Some((_, ids, any)) => {
                ids.push(j.id);
                *any |= deploy;
            }
            None => out.push((a.service_id, vec![j.id], deploy)),
        }
    }

    out.into_iter().filter(|(_, _, any)| *any).map(|(s, ids, _)| (s, ids)).collect()
}

#[cfg(test)]
mod tests {
    use forge_core::model::JobStatus;
    use forge_core::{Timestamp, UserId};

    use super::*;

    fn job(kind: &str, service: ServiceId, action: &str) -> Job {
        Job {
            id: JobId::new(),
            kind: kind.into(),
            workspace_id: None,
            resource: EntityRef::new(EntityKind::Service, service),
            principal: Principal::User(UserId::new()),
            context: AuthzContext::default(),
            idempotency_key: None,
            payload: json!({ "service_id": service, "server_id": ServerId::new(), "action": action }),
            state: json!({}),
            status: JobStatus::Queued,
            current_step: 0,
            attempts: 0,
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
    fn deploys_are_grouped_per_service_and_removals_left_out() {
        let (moved, removed, fresh) = (ServiceId::new(), ServiceId::new(), ServiceId::new());
        let jobs = [
            job(APP_ACTION_KIND, moved, "deploy"),
            job(APP_ACTION_KIND, removed, "remove"),
            job(APP_ACTION_KIND, moved, "remove"),
            job(APP_ACTION_KIND, fresh, "deploy"),
            job("stack.action", fresh, "deploy"),
        ];

        let got = deploys_by_service(&jobs);

        assert_eq!(got, vec![(moved, vec![jobs[0].id, jobs[2].id]), (fresh, vec![jobs[3].id])]);
    }
}
