//! Rollouts: one `agent.rollout` job on the platform, batch by batch, and
//! the agent follow-up of a server update (D-098).

use forge_core::model::{AuditOutcome, Job, NewJob};
use forge_core::{AccessRequest, Action, DomainError, EntityRef, ServerId};
use serde_json::{Value, json};

use super::AgentUpdates;
use super::service::is_denial;
use crate::error::{NodesError, NodesResult};
use crate::jobs::agent_rollout::{KIND as ROLLOUT, MAX_BATCH};
use crate::jobs::agent_update::{SUBMIT_LOCK, active_jobs};
use crate::packages::RunAs;

/// How long the follow-up waits for agents to reconnect after the restart.
const FOLLOW_UP_WAIT: std::time::Duration = std::time::Duration::from_secs(180);
const FOLLOW_UP_POLL: std::time::Duration = std::time::Duration::from_secs(15);

/// Who started a rollout: a person in the API, the follow-up of a server
/// update, or the automatic updates. Recorded in the job's payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolloutOrigin {
    Manual,
    Update,
    Auto,
}

impl RolloutOrigin {
    /// The name in the job's payload.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Update => "update",
            Self::Auto => "auto",
        }
    }
}

impl AgentUpdates {
    /// Submits an `agent.rollout` job as `who` (shared by the API and the
    /// background tasks). Every node is checked for `server.command` up
    /// front, so a rollout never stops halfway on a permission it lacked; on
    /// the automatic path each refused node is audited. Only one rollout is
    /// queued or running at a time: a waiting rollout holds a worker slot, so
    /// several could stall the job engine.
    pub async fn submit_rollout(
        &self,
        ids: Vec<ServerId>,
        batch: usize,
        who: RunAs,
        origin: RolloutOrigin,
    ) -> NodesResult<Job> {
        let RunAs { principal, context: ctx } = who;

        if ids.is_empty() {
            return Err(DomainError::Conflict("no outdated online Linux node to update".into()).into());
        }

        if ids.len() > 500 {
            return Err(NodesError::bad_request("at most 500 nodes per rollout"));
        }

        if batch == 0 || batch > MAX_BATCH {
            return Err(NodesError::bad_request("batch: 1 to 100 nodes"));
        }

        if self.concurrency < 2 {
            return Err(DomainError::Conflict("rollouts need [jobs] concurrency of at least 2".into()).into());
        }

        let mut refused: Option<(DomainError, Vec<ServerId>)> = None;

        for id in &ids {
            let req = AccessRequest::new(principal.clone(), Action::ServerCommand, EntityRef::server(*id), ctx);
            if let Err(e) = self.authz.authorize(&req).await {
                refused.get_or_insert_with(|| (e, Vec::new())).1.push(*id);
            }
        }

        if let Some((cause, nodes)) = refused {
            if origin == RolloutOrigin::Auto {
                for id in &nodes {
                    self.audit_system(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_NODE_REFUSED,
                        AuditOutcome::Denied,
                        json!({ "as": principal.to_string(), "server_id": id, "target": self.target() }),
                    )
                    .await;
                }
            }

            return Err(NodesError::NodesRefused { cause, refused: nodes.len(), of: ids.len() });
        }

        // Each child job is filed under its node's own workspace.
        let workspaces: serde_json::Map<String, Value> = self
            .servers
            .list_servers(None)
            .await?
            .into_iter()
            .filter(|s| ids.contains(&s.id))
            .map(|s| (s.id.to_string(), json!(s.workspace_id)))
            .collect();
        let _guard = SUBMIT_LOCK.lock().await;

        if let Some(j) = active_jobs(&*self.job_records, ROLLOUT).await?.first() {
            return Err(DomainError::Conflict(format!(
                "rollout {} is still queued or running: wait for it to finish or cancel it",
                j.id
            ))
            .into());
        }

        // On the platform, not a workspace: the rollout lists nodes (and their
        // errors) from every workspace, so only platform-wide roles see or
        // cancel it.
        Ok(self
            .jobs
            .submit(NewJob {
                kind: ROLLOUT.into(),
                workspace_id: None,
                resource: EntityRef::platform(),
                principal,
                context: ctx,
                idempotency_key: None,
                payload: json!({
                    "server_ids": ids, "workspaces": workspaces, "batch": batch, "origin": origin.as_str(),
                    "target": self.target(),
                }),
                max_attempts: 1,
            })
            .await?)
    }

    /// The agent follow-up of a server update (D-098): once the new server
    /// serves and the agents have reconnected, one canary rollout of every
    /// outdated online Linux agent to this version, as the person who
    /// applied the update (every node re-authorized as `server.command`).
    /// Audited as `system.update.agents` with the outcome.
    pub async fn follow_up(&self, who: RunAs, batch: usize) {
        let whom = who.principal.to_string();

        // Wait until the reconnecting fleet settles: the same outdated set on two
        // polls in a row, or the deadline.
        let deadline = tokio::time::Instant::now() + FOLLOW_UP_WAIT;
        let mut last: Option<Vec<ServerId>> = None;

        let ids = loop {
            tokio::time::sleep(FOLLOW_UP_POLL).await;

            let now = match self.outdated_ids().await {
                Ok(ids) => ids,
                Err(e) => {
                    tracing::warn!(error = %(self.error_message)(e), "agent follow-up: listing nodes failed");
                    Vec::new()
                }
            };

            if (!now.is_empty() && last.as_ref() == Some(&now)) || tokio::time::Instant::now() >= deadline {
                break now;
            }

            last = Some(now);
        };

        if ids.is_empty() {
            self.audit_system(
                forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                AuditOutcome::Success,
                json!({ "as": whom, "target": self.target(), "nodes": 0, "result": "nothing to update" }),
            )
            .await;

            return;
        }

        let n = ids.len();

        match self.submit_rollout(ids, batch, who, RolloutOrigin::Update).await {
            Ok(job) => {
                self.audit_system(
                    forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                    AuditOutcome::Success,
                    json!({ "as": whom, "job": job.id, "nodes": n, "batch": batch, "target": self.target() }),
                )
                .await;
            }
            Err(e) => {
                let outcome = if is_denial(&e) { AuditOutcome::Denied } else { AuditOutcome::Failure };
                let message = (self.error_message)(e);

                tracing::warn!(error = %message, "agent follow-up of the update was not started");
                self.audit_system(
                    forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                    outcome,
                    json!({ "as": whom, "target": self.target(), "nodes": n, "error": message }),
                )
                .await;
            }
        }
    }
}
