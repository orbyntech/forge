//! The agent-updates service and the ports it holds.

use std::sync::Arc;

use forge_core::ports::{
    AuditRecorder, Authorizer, JobRepository, ServerRepository, SettingsRepository, UserRepository,
};
use forge_core::{Clock, DomainError, ServerId};
use forge_jobs::JobEngine;

use crate::agent_update_overview::AgentUpdateOverview;
use crate::error::{NodesError, NodesResult};

/// The agent-update use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct AgentUpdates {
    /// Every node's agent version and what an update would do.
    pub overview: Arc<AgentUpdateOverview>,
    pub servers: Arc<dyn ServerRepository>,
    /// The automatic update setting.
    pub settings: Arc<dyn SettingsRepository>,
    /// The person automatic rollouts run as must still be enabled.
    pub users: Arc<dyn UserRepository>,
    /// Updates and rollouts already queued or running.
    pub job_records: Arc<dyn JobRepository>,
    /// Checks `server.command` on every node of a rollout up front.
    pub authz: Arc<dyn Authorizer>,
    pub jobs: Arc<JobEngine>,
    /// Records what Forge does on its own (follow-up and automatic rollouts).
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    /// `[jobs] concurrency`: a waiting rollout holds a worker slot.
    pub concurrency: usize,
    /// The text the API would answer an error with, for the audit log.
    pub error_message: fn(NodesError) -> String,
}

impl AgentUpdates {
    /// The agent version this control plane hands out (`MANIFEST.json` in
    /// the agent folder, else this server's version).
    #[must_use]
    pub fn target(&self) -> &str {
        self.overview.target()
    }

    /// The nodes "every outdated node" covers: outdated, online, and able to
    /// update themselves (or not saying; see [`crate::agent_update_policy`]).
    pub async fn outdated_ids(&self) -> NodesResult<Vec<ServerId>> {
        Ok(self.overview.eligible_ids().await?)
    }

    /// Records a `system:forge` event; a failed write is logged.
    pub(super) async fn audit_system(
        &self,
        action: &str,
        outcome: forge_core::model::AuditOutcome,
        details: serde_json::Value,
    ) {
        if let Err(e) = self.audit.record_system(action, outcome, details).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }
}

/// Whether `e` is a refusal of the caller (the API's 401 or 403), audited
/// as denied rather than failed.
#[must_use]
pub fn is_denial(e: &NodesError) -> bool {
    let domain = match e {
        NodesError::Domain(d) | NodesError::NodesRefused { cause: d, .. } => d,
        NodesError::BadRequest(_) | NodesError::Throttled(_) => return false,
    };

    matches!(domain, DomainError::Denied(_) | DomainError::StepUpRequired(_) | DomainError::Unauthenticated)
}
