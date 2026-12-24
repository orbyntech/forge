//! Stopping the jobs of a principal that was disabled (D-284). Their steps
//! would be refused anyway (the runner re-authorizes every step and an
//! inactive principal is denied); cancelling them ends them now and
//! records why.

use forge_core::model::{AuditOutcome, JobFilter, JobStatus};
use forge_core::{DomainResult, EntityKind, EntityRef, JobId, Principal};

use super::JobEngine;

/// Jobs read per query while cancelling.
const PAGE: u32 = 500;
/// Queries per status at most, so a runaway submitter cannot loop forever.
const MAX_PAGES: usize = 20;

impl JobEngine {
    /// Cancels every queued or running job of `principal`, recorded in the
    /// audit log as `job.cancel` by `actor` (the administrator). Running
    /// steps in this process stop at once. Returns the cancelled ids. Safe
    /// to repeat.
    pub async fn cancel_jobs_of(&self, principal: &Principal, actor: &str) -> DomainResult<Vec<JobId>> {
        let mut cancelled = Vec::new();

        for status in [JobStatus::Queued, JobStatus::Running] {
            for _ in 0..MAX_PAGES {
                let filter = JobFilter {
                    principal: Some(principal.clone()),
                    status: Some(status),
                    limit: PAGE,
                    ..JobFilter::default()
                };
                let page = self.repo.list_jobs(&filter).await?;
                let mut changed = 0;

                for job in &page {
                    if !self.repo.cancel_job(job.id, self.clock.now()).await? {
                        continue;
                    }

                    changed += 1;
                    cancelled.push(job.id);
                    let resource = EntityRef::new(EntityKind::Job, job.id);
                    self.audit_job_event(
                        actor,
                        "job.cancel",
                        &resource,
                        job.workspace_id,
                        AuditOutcome::Success,
                        super::Audited::job(&job.kind),
                    )
                    .await;
                    let mut j = job.clone();
                    j.status = JobStatus::Cancelled;
                    self.emit(&j, None);

                    // Stop the step now if it runs in this process.
                    if let Some(n) = self.cancels.lock().ok().and_then(|c| c.get(&job.id).cloned()) {
                        n.notify_one();
                    }
                }

                if page.len() < PAGE as usize || changed == 0 {
                    break;
                }
            }
        }

        Ok(cancelled)
    }
}
