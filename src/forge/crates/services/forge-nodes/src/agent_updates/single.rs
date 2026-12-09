//! A single node's update: one `agent.update` job per node and version.

use forge_core::model::{AgentStatus, Job, JobStatus, NewJob};
use forge_core::{DomainError, EntityRef, ServerId, WorkspaceId};
use serde_json::json;

use super::AgentUpdates;
use crate::error::{NodesError, NodesResult};
use crate::jobs::agent_update::{KIND as UPDATE, SUBMIT_LOCK, active_update};
use crate::packages::RunAs;

/// Most attempts of one node's update to one version.
const MAX_UPDATE_ATTEMPTS: u32 = 1000;

/// A refused update: the error to answer with, and the node's workspace
/// when the refusal is audited as a denial (another update is in flight).
#[derive(Debug)]
pub struct UpdateRefused {
    pub audit_in: Option<WorkspaceId>,
    pub error: NodesError,
}

impl From<NodesError> for UpdateRefused {
    fn from(error: NodesError) -> Self {
        Self { audit_in: None, error }
    }
}

impl From<DomainError> for UpdateRefused {
    fn from(error: DomainError) -> Self {
        NodesError::from(error).into()
    }
}

impl AgentUpdates {
    /// Idempotency key of a single update: one queued or running update per
    /// node and target version (a double submit finds it), but a failed or
    /// cancelled one does not block a retry: each ended attempt moves the
    /// key on (`…`, `…:r1`, `…:r2`…). Looked up key by key, so old attempts
    /// are found however many jobs ran since.
    async fn update_key(&self, id: ServerId) -> NodesResult<String> {
        let base = format!("agent.update:{id}:{}", self.target());

        for n in 0..MAX_UPDATE_ATTEMPTS {
            let key = if n == 0 { base.clone() } else { format!("{base}:r{n}") };
            match self.job_records.find_job_by_key(UPDATE, &key).await? {
                Some(j) if matches!(j.status, JobStatus::Failed | JobStatus::Cancelled) => {}
                // Free, or queued, running or succeeded: a submit with it finds that job.
                _ => return Ok(key),
            }
        }

        Err(DomainError::Conflict(format!(
            "this node's update to {} failed {MAX_UPDATE_ATTEMPTS} times; fix the node before trying again",
            self.target()
        ))
        .into())
    }

    /// Queues node `id`'s update as `who`, who the caller has authorized
    /// for `server.command` on it.
    pub async fn submit_update(&self, id: ServerId, who: RunAs) -> Result<Job, UpdateRefused> {
        // Any failure to read the node answers as before: not found.
        let node = self.servers.get_server(id).await.map_err(|_| DomainError::NotFound("node not found".into()))?;
        if node.status == AgentStatus::Revoked {
            return Err(DomainError::Conflict("the node is revoked".into()).into());
        }

        // One update per node at a time: a rollout's update (or another key)
        // already in flight is not doubled. A double submit still finds its job.
        let _guard = SUBMIT_LOCK.lock().await;
        let key = self.update_key(id).await?;

        if let Some(other) = active_update(&*self.job_records, id).await?
            && other.idempotency_key.as_deref() != Some(key.as_str())
        {
            let why = format!("another update of this node is queued or running (job {})", other.id);

            return Err(UpdateRefused { audit_in: Some(node.workspace_id), error: DomainError::Conflict(why).into() });
        }

        Ok(self
            .jobs
            .submit(NewJob {
                kind: UPDATE.into(),
                workspace_id: Some(node.workspace_id),
                resource: EntityRef::server(id),
                principal: who.principal,
                context: who.context,
                idempotency_key: Some(key),
                payload: json!({ "server_id": id, "target": self.target() }),
                max_attempts: 3,
            })
            .await
            .map_err(NodesError::from)?)
    }
}
