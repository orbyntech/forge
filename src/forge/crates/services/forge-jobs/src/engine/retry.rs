//! Retrying a finished job (`POST /jobs/{id}/retry`): only kinds whose
//! handler says they are safe to run again as they were
//! ([`crate::JobHandler::retryable`]), only within [`RETRY_WINDOW`] of the
//! finish, and someone else's job only with `workspace.manage`.

use std::time::Duration;

use forge_core::model::{Job, JobStatus, NewJob};
use forge_core::{AccessRequest, Action, AuthzContext, DomainError, DomainResult, EntityRef, JobId, Principal};

use super::JobEngine;

/// How long after it finished a job may still be retried.
pub const RETRY_WINDOW: Duration = Duration::from_secs(7 * 24 * 3600);

impl JobEngine {
    /// Submits a new job with the kind, target, input and attempt limit of
    /// a finished job that failed or was cancelled, as `principal`. Checks
    /// `job.retry` on the old job and, when someone else submitted it,
    /// `workspace.manage` on its workspace; then authorizes the new one like
    /// any submission ([`JobEngine::submit`]: `job.create` and the handler's
    /// action, with `ctx`). The old job is left as it is.
    ///
    /// `Conflict` when the job is still queued or running, succeeded,
    /// finished more than [`RETRY_WINDOW`] ago, or is of a kind that is not
    /// [`retryable`](crate::JobHandler::retryable). The caller records the
    /// retry in the audit log (the new job's `job.submit` is recorded here).
    pub async fn retry(&self, id: JobId, principal: Principal, ctx: AuthzContext) -> DomainResult<Job> {
        let resource = EntityRef::new(forge_core::EntityKind::Job, id);
        self.authz.authorize(&AccessRequest::new(principal.clone(), Action::JobRetry, resource, ctx)).await?;
        let old = self.repo.get_job(id).await?;
        self.check_retry(&old)?;

        // Someone else's job runs again under the retrying user's name with
        // its old input: an administrator's decision.
        if old.principal != principal {
            let scope = old.workspace_id.map_or_else(EntityRef::platform, EntityRef::workspace);
            let req = AccessRequest::new(principal.clone(), Action::WorkspaceManage, scope, ctx);

            if self.authz.authorize(&req).await.is_err() {
                return Err(DomainError::Denied(format!(
                    "job {id} was started by {}; retrying another person's job needs workspace.manage",
                    old.principal
                )));
            }
        }

        self.submit(NewJob {
            kind: old.kind,
            workspace_id: old.workspace_id,
            resource: old.resource,
            principal,
            context: ctx,
            idempotency_key: None,
            payload: old.payload,
            max_attempts: old.max_attempts,
        })
        .await
    }

    /// Why `old` cannot be retried, if it cannot: its status, its kind or
    /// its age.
    fn check_retry(&self, old: &Job) -> DomainResult<()> {
        if !matches!(old.status, JobStatus::Failed | JobStatus::Cancelled) {
            return Err(DomainError::Conflict(format!(
                "job {} is {}: only a failed or cancelled job can be retried",
                old.id,
                old.status.as_str()
            )));
        }

        if !self.registry.get(&old.kind).is_some_and(|h| h.retryable()) {
            return Err(DomainError::Conflict(format!(
                "`{}` jobs cannot be retried as they were: start the change again where it was made, so its checks run now",
                old.kind
            )));
        }

        let window = i64::try_from(RETRY_WINDOW.as_millis()).unwrap_or(i64::MAX);

        if self.clock.now().0.saturating_sub(old.updated_at.0) > window {
            return Err(DomainError::Conflict(format!(
                "job {} finished more than 7 days ago; start the change again instead",
                old.id
            )));
        }

        Ok(())
    }
}
