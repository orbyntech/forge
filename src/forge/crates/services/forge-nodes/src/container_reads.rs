//! Read-only container operations on one node, answered in the same call:
//! one signed command to the node, no job (D-310). The caller authorizes
//! first ([`crate::jobs::agent_command::required_action`]); operations that
//! change a container, and an `inspect` that reveals environment values,
//! stay `agent.command` jobs.

use std::time::Duration;

use forge_core::JobId;
use forge_core::model::{AgentStatus, Server};
use forge_proto::Command;
use serde::Serialize;
use serde_json::Value;

use crate::jobs::agent_command::{CONTAINER_READ, reveals_container_env};
use crate::node_rpc::{NodeRpc, RpcError};

/// How long the node has to answer a read.
pub const READ_WAIT: Duration = Duration::from_secs(25);

/// Where a container operation stands when the call answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus {
    Succeeded,
    Failed,
    /// Only for operations that run as a job: follow `job_id`.
    Running,
}

/// The answer of `POST /servers/{id}/containers`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerAnswer {
    /// The job of an operation that runs as one; `null` for a read.
    pub job_id: Option<JobId>,
    pub status: AnswerStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ContainerAnswer {
    /// The operation succeeded with `result`.
    #[must_use]
    pub const fn succeeded(job_id: Option<JobId>, result: Value) -> Self {
        Self { job_id, status: AnswerStatus::Succeeded, result: Some(result), error: None }
    }

    /// The operation failed; `error` says why.
    #[must_use]
    pub const fn failed(job_id: Option<JobId>, error: Option<String>) -> Self {
        Self { job_id, status: AnswerStatus::Failed, result: None, error }
    }

    /// The job still runs.
    #[must_use]
    pub const fn running(job_id: JobId) -> Self {
        Self { job_id: Some(job_id), status: AnswerStatus::Running, result: None, error: None }
    }
}

/// Why a read has no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContainerReadError {
    #[error("the node is revoked")]
    Revoked,
    #[error("the node is not connected")]
    Offline,
    #[error("the node did not answer in time")]
    Timeout,
    /// The node, or the way to it, refused or failed the command.
    #[error("{0}")]
    Node(RpcError),
}

impl From<RpcError> for ContainerReadError {
    fn from(e: RpcError) -> Self {
        match e {
            RpcError::Timeout => Self::Timeout,
            other => Self::Node(other),
        }
    }
}

/// Whether an `agent.command` payload is a container operation that only
/// reads.
#[must_use]
pub fn is_container_read(payload: &Value) -> bool {
    let field = |path: &str| payload.pointer(path).and_then(Value::as_str);

    field("/command/type") == Some("container") && field("/command/op").is_some_and(|op| CONTAINER_READ.contains(&op))
}

/// Whether the operation is answered in the call. Revealing environment
/// values keeps its job (D-101).
#[must_use]
pub fn answers_without_job(payload: &Value) -> bool {
    is_container_read(payload) && !reveals_container_env(payload)
}

/// Reads containers on one node.
#[derive(Debug, Clone)]
pub struct ContainerReads {
    pub rpc: NodeRpc,
}

impl ContainerReads {
    /// Runs the read `command` on `server` for `principal` and answers with
    /// its result, or with why there is none.
    pub async fn answer(&self, server: &Server, principal: &str, command: Command) -> ContainerAnswer {
        match self.read(server, principal, command).await {
            Ok(result) => ContainerAnswer::succeeded(None, result),
            Err(e) => ContainerAnswer::failed(None, Some(e.to_string())),
        }
    }

    async fn read(&self, server: &Server, principal: &str, command: Command) -> Result<Value, ContainerReadError> {
        // A node that is away would leave the command waiting in its queue.
        match server.status {
            AgentStatus::Online => {}
            AgentStatus::Revoked => return Err(ContainerReadError::Revoked),
            AgentStatus::Pending | AgentStatus::Offline => return Err(ContainerReadError::Offline),
        }

        let text = self.rpc.call_text(server.id, principal, command, READ_WAIT).await?;

        // Some agents answer with plain text instead of JSON.
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }
}

#[cfg(test)]
mod tests;
