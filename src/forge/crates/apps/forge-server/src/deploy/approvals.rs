//! As whom a strategy deploy runs when its privileged settings rest on an
//! earlier approval (D-193): a rollout has one principal, so the approvals
//! of all its nodes must be the same person's.

use forge_core::model::Job;
use forge_core::{DomainResult, JobId, Principal, ServerId};

use super::{DeployService, Prepared, Starter, release_app};
use crate::privileged_approval::{self, Approval, ApprovalRules, covering};

/// The privileged settings of a prepared release and who approved them.
#[derive(Debug, Clone)]
pub enum Privileged {
    /// It has none.
    None,
    /// Earlier approvals cover every node.
    Approved { starter: Starter, approved_by: Vec<(JobId, Principal, ServerId)> },
    /// Nobody approved these for all nodes, or not one person did.
    Unapproved(Vec<String>),
}

impl DeployService {
    /// Reads the privileged settings of `p` on each of its nodes and the
    /// approvals that cover them under `rules`.
    pub async fn privileged(&self, p: &Prepared, rules: &ApprovalRules) -> DomainResult<Privileged> {
        let app = release_app(&p.app, &p.release);
        let spec = crate::jobs::app::build_spec(&app, None).map_err(forge_core::DomainError::Invalid)?;
        let mut all: Vec<String> = Vec::new();
        let mut found: Vec<(ServerId, Approval)> = Vec::new();
        let mut missing = false;

        for node in &p.nodes {
            let roots = forge_core::stacks::bind_roots(self.files.as_ref(), *node).await;
            let mounts = crate::jobs::app::privileged_mounts(&spec, &roots);
            if mounts.is_empty() {
                continue;
            }

            match covering(self.settings.as_ref(), self.job_records.as_ref(), &app, *node, &mounts, rules).await? {
                Some(a) => found.push((*node, a)),
                None => missing = true,
            }

            all.extend(mounts);
        }

        all.sort_unstable();
        all.dedup();

        if all.is_empty() {
            return Ok(Privileged::None);
        }

        let Some((_, first)) = found.first().cloned() else { return Ok(Privileged::Unapproved(all)) };
        let one_person = found.iter().all(|(_, a)| a.principal == first.principal && a.context == first.context);

        if missing || !one_person {
            return Ok(Privileged::Unapproved(all));
        }

        Ok(Privileged::Approved {
            starter: Starter { principal: first.principal, context: first.context, privileged_mounts: all },
            approved_by: found.into_iter().map(|(n, a)| (a.job, a.principal, n)).collect(),
        })
    }

    /// Records `job`, a rollout of `p`, as the approval of its privileged
    /// settings on every node, by `by`.
    pub async fn record_approval(
        &self,
        p: &Prepared,
        job: JobId,
        by: &privileged_approval::Approver,
    ) -> DomainResult<()> {
        let app = release_app(&p.app, &p.release);

        for node in &p.nodes {
            privileged_approval::record(self.settings.as_ref(), &app, *node, job, by.clone(), by.at).await?;
        }

        Ok(())
    }

    /// The rollout job a deployment runs as.
    pub async fn job(&self, id: JobId) -> DomainResult<Job> {
        self.job_records.get_job(id).await
    }
}
