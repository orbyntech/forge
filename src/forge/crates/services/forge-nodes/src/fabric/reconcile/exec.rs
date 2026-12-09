//! Running one fabric command on a node as the principal who applied the
//! network, with a typed error.

use forge_catalog::fabric::FabricOp;
use forge_catalog::node_command::NodeCommand;
use forge_core::model::Server;
use forge_core::node_jobs::{AppliedBy, NodeJob, NodeJobError, NodeJobOutcome};
use serde_json::Value;

use super::{FabricReconciler, WAIT};

/// Why a fabric step failed. The text is what the node's state shows.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StepError {
    /// The job could not start: the API's text for that error.
    #[error("{0}")]
    NotStarted(String),
    #[error("the node did not answer in time")]
    Timeout,
    /// The job failed: its error, or `command failed`.
    #[error("{0}")]
    Failed(String),
    /// The node refused the command with this message.
    #[error("{0}")]
    Refused(String),
    #[error("the node returned no public key")]
    NoKey,
    /// The node's key or the mesh plan is not valid.
    #[error("{0}")]
    Plan(String),
}

/// The answer to a fabric command: its output, or a coded refusal the
/// reconciler acts on (`jobs::agent_command` records it as the output).
pub(super) enum Answer {
    Done(Value),
    Refused { code: String, message: String },
}

impl FabricReconciler {
    /// Run one fabric command on a node and return its output; a coded
    /// refusal is an error here.
    pub(super) async fn exec(&self, by: &AppliedBy, node: &Server, op: FabricOp) -> Result<Value, StepError> {
        match self.exec_coded(by, node, op).await? {
            Answer::Done(v) => Ok(v),
            Answer::Refused { message, .. } => Err(StepError::Refused(message)),
        }
    }

    /// Run one fabric command on a node, keeping a coded refusal apart.
    pub(super) async fn exec_coded(&self, by: &AppliedBy, node: &Server, op: FabricOp) -> Result<Answer, StepError> {
        let out = self.exec_raw(by, node, op).await?;

        let Some(refusal) = out.get("refusal") else { return Ok(Answer::Done(out)) };
        let code = refusal.get("code").and_then(Value::as_str).unwrap_or_default().to_owned();
        let message = refusal.get("message").and_then(Value::as_str).unwrap_or("refused").to_owned();

        Ok(Answer::Refused { code, message })
    }

    async fn exec_raw(&self, by: &AppliedBy, node: &Server, op: FabricOp) -> Result<Value, StepError> {
        let not_started = |e: NodeJobError| StepError::NotStarted((self.ports.error_message)(e));
        let command = NodeCommand::Fabric { op }.to_value().map_err(|e| not_started(e.into()))?;
        let job = NodeJob {
            principal: by.principal.clone(),
            context: by.context,
            server: node.id,
            command,
            wait: WAIT,
            endpoint: None,
        };

        match self.ports.jobs.run(job).await.map_err(not_started)? {
            NodeJobOutcome::Succeeded { result, .. } => Ok(result.unwrap_or(Value::Null)),
            NodeJobOutcome::Running { .. } => Err(StepError::Timeout),
            NodeJobOutcome::Failed { error, .. } => {
                Err(StepError::Failed(error.unwrap_or_else(|| "command failed".into())))
            }
        }
    }
}
