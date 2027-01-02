//! As whom the reconciler acts, and whether it may.
//!
//! It has no rights of its own: every job runs as a person who did the same
//! before. A deploy that needs `stack.privileged` runs as the person who
//! approved these settings, and only while the definition is still the one
//! they approved (D-302): otherwise an edit nobody approved would reach a
//! node with an earlier administrator's rights.

use forge_core::model::{AuditOutcome, Service, ServiceInstance};
use forge_core::{AuthzContext, DomainResult, Principal, ServerId};
use serde_json::json;

use super::{AUDIT_REFUSED, ServiceReconciler, poisoned};
use crate::privileged_approval::{self, ApprovalRules, Approver, Record};

const NO_JOB: &str = "no earlier job records who runs it";
const DISABLED: &str = "the person who last ran or approved it is disabled";
const REMOVED: &str = "the person who last ran or approved it was removed";
const NOT_APPROVED: &str = "nobody approved its privileged settings as they are now; deploy the service once by hand";

/// Who a job runs as.
pub(super) struct Acting {
    pub principal: Principal,
    pub context: AuthzContext,
    /// The volumes and settings that need `stack.privileged`.
    pub mounts: Vec<String>,
    /// For a deploy that needs them: their approval.
    pub approval: Option<Record>,
}

impl Acting {
    /// The approval to record for a node the service moves to.
    pub(super) fn approver(&self) -> Option<Approver> {
        self.approval.as_ref().map(|r| Approver {
            principal: self.principal.clone(),
            verified: r.verified,
            proof: r.proof,
            at: r.at,
        })
    }
}

impl ServiceReconciler {
    /// The principal and context of the instance's last job, when that
    /// person still exists and is enabled. Otherwise audits a refusal (once
    /// per instance until it can act again) and returns `None`.
    pub(super) async fn acting_as(
        &self,
        app: &Service,
        i: &ServiceInstance,
        action: &str,
    ) -> DomainResult<Option<Acting>> {
        let last = match i.last_job_id {
            // A job that cannot be read names nobody, which is refused.
            Some(id) => self.job_repo.get_job(id).await.ok(),
            None => None,
        };

        let Some(job) = last else { return self.refuse(app, i, action, NO_JOB).await };
        let acting = Acting { principal: job.principal, context: job.context, mounts: Vec::new(), approval: None };

        self.if_active(app, i, action, acting).await
    }

    /// As [`Self::acting_as`], for a deploy of `i`'s service to `target`:
    /// its own node, or the one it moves to. Privileged settings need an
    /// approval for `i`'s node that covers what `target` needs.
    pub(super) async fn deploying_as(
        &self,
        app: &Service,
        i: &ServiceInstance,
        target: ServerId,
    ) -> DomainResult<Option<Acting>> {
        let mounts = self.privileged_mounts(app, target).await;

        if mounts.is_empty() {
            return self.acting_as(app, i, "deploy").await;
        }

        // No age limit: this keeps running what was approved, unchanged.
        let rules = ApprovalRules { mfa_required: self.mfa_policy.required(), max_age: None, now: self.clock.now() };
        let approval = privileged_approval::covering(
            self.settings.as_ref(),
            self.job_repo.as_ref(),
            app,
            i.server_id,
            &mounts,
            &rules,
        )
        .await?;

        let Some(a) = approval else { return self.refuse(app, i, "deploy", NOT_APPROVED).await };
        let acting = Acting { principal: a.principal, context: a.context, mounts, approval: Some(a.record) };

        self.if_active(app, i, "deploy", acting).await
    }

    /// `acting`, unless that person was disabled or removed.
    async fn if_active(
        &self,
        app: &Service,
        i: &ServiceInstance,
        action: &str,
        acting: Acting,
    ) -> DomainResult<Option<Acting>> {
        let Principal::User(user) = acting.principal;

        match self.users.get_user(user).await {
            Ok(u) if !u.disabled => {}
            Ok(_) => return self.refuse(app, i, action, DISABLED).await,
            Err(_) => return self.refuse(app, i, action, REMOVED).await,
        }

        self.refused.lock().map_err(|_| poisoned())?.remove(&(app.id, i.server_id));

        Ok(Some(acting))
    }

    /// Audits, once until it can act again, that Forge leaves `i` alone.
    async fn refuse(
        &self,
        app: &Service,
        i: &ServiceInstance,
        action: &str,
        why: &str,
    ) -> DomainResult<Option<Acting>> {
        let first = self.refused.lock().map_err(|_| poisoned())?.insert((app.id, i.server_id));

        if first {
            let details = json!({ "service": app.name, "server_id": i.server_id, "action": action, "reason": why });
            self.record(app, AUDIT_REFUSED, AuditOutcome::Denied, details).await;
        }

        Ok(None)
    }

    /// Volumes and settings of `app` that need `stack.privileged` on `server`.
    async fn privileged_mounts(&self, app: &Service, server: ServerId) -> Vec<String> {
        // The job refuses a definition that cannot be read.
        let Ok(spec) = crate::jobs::app::build_spec(app, None) else { return Vec::new() };
        let roots = forge_core::stacks::bind_roots(self.files.as_ref(), server).await;

        crate::jobs::app::privileged_mounts(&spec, &roots)
    }
}
