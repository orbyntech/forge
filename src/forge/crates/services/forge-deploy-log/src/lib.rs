//! The deploy log: every deploy that is not a release rollout becomes a
//! deploy run, so the deployments feed and its counts cover every deploy.
//!
//! A release rollout writes its own `deployments` row (`DeployService` in
//! `forge-server`). A manual or webhook service deploy, a stack deploy and a
//! tag watch's redeploy only submit jobs; [`DeployLog::record`] keeps which
//! jobs one such request submitted, what it deployed, what started it and
//! as whom. The run's state is never stored: the feed derives it from the
//! jobs when it is read (`forge_core::deploy_feed::RunJobCounts::state`), so
//! no loop has to follow the jobs.
//!
//! This crate is narrow on purpose: it is the workloads area's piece that
//! may not grow `forge-server`, and moves into `forge-workloads` with the
//! rest of the area.

use std::sync::Arc;

use forge_core::deploy_feed::{DeployRun, DeployRunRepository, DeploySource, DeployTarget};
use forge_core::{Clock, DeploymentId, DomainError, DomainResult, JobId, Principal, WorkspaceId};

/// One deploy to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployRequest {
    pub workspace: WorkspaceId,
    pub target: DeployTarget,
    /// Any source but [`DeploySource::Release`].
    pub source: DeploySource,
    /// The jobs the deploy submitted, in order.
    pub jobs: Vec<JobId>,
    /// Who it ran as.
    pub by: Principal,
}

/// Records deploy runs.
#[derive(Debug, Clone)]
pub struct DeployLog {
    runs: Arc<dyn DeployRunRepository>,
    clock: Arc<dyn Clock>,
}

impl DeployLog {
    /// A log that writes to `runs`, stamped by `clock`.
    #[must_use]
    pub fn new(runs: Arc<dyn DeployRunRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { runs, clock }
    }

    /// Records `req` as a run and returns its id; `None` when it submitted
    /// no job (nothing was deployed). A release rollout is refused: it has
    /// its own record.
    pub async fn record(&self, req: DeployRequest) -> DomainResult<Option<DeploymentId>> {
        if req.source == DeploySource::Release {
            return Err(DomainError::Invalid("a release rollout is recorded as a deployment, not a deploy run".into()));
        }

        if req.jobs.is_empty() {
            return Ok(None);
        }

        let run = DeployRun {
            id: DeploymentId::new(),
            workspace: req.workspace,
            target: req.target,
            source: req.source,
            jobs: req.jobs,
            created_by: req.by,
            created_at: self.clock.now(),
        };
        self.runs.insert_run(&run).await?;

        Ok(Some(run.id))
    }

    /// [`Self::record`] for a deploy whose jobs were already submitted: a
    /// failure is logged, not returned. The jobs run either way, and an error
    /// would make the caller think the deploy failed and start it again.
    pub async fn note(&self, req: DeployRequest) {
        let (source, target) = (req.source, req.target);

        if let Err(e) = self.record(req).await {
            tracing::error!(source = source.as_str(), ?target, error = %e, "recording a deploy run failed");
        }
    }
}
