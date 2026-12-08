//! Running one command on a node as an audited `agent.command` job and
//! waiting for its answer: the port the feature areas use (S10). The server
//! implements it over the job engine and the agent hub; the job runner
//! authorizes the principal before every step, as for any job.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{AuthzContext, DomainError, JobId, Principal, ServerId, Timestamp};

/// Who a background reconciler acts as: the caller who last applied the
/// thing it keeps current, and when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedBy {
    pub principal: Principal,
    pub context: AuthzContext,
    pub at: Timestamp,
}

/// Marks a command sent by the endpoint flow, after its own checks: the
/// site's id, and whether the job adds the uploaded certificate's key to a
/// site `apply` (only after authorizing the certificate's use).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointFlow {
    pub site: String,
    pub attach_certificate: bool,
}

/// One command for one node.
#[derive(Debug, Clone)]
pub struct NodeJob {
    pub principal: Principal,
    pub context: AuthzContext,
    pub server: ServerId,
    /// The command's serialised form, as the job stores it.
    pub command: Value,
    /// How long to wait for the answer before reporting the job as running.
    pub wait: Duration,
    pub endpoint: Option<EndpointFlow>,
}

/// How a node job stood when the wait ended.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeJobOutcome {
    /// The node answered; `result` is the job's `output`, if any.
    Succeeded { job_id: JobId, result: Option<Value> },
    /// The job failed or was cancelled.
    Failed { job_id: JobId, error: Option<String> },
    /// No answer yet; the job keeps running.
    Running { job_id: JobId },
}

impl NodeJobOutcome {
    /// The JSON the API has always answered with: `job_id`, `status` and
    /// `result` or `error`.
    #[must_use]
    pub fn to_value(&self) -> Value {
        match self {
            Self::Succeeded { job_id, result } => json!({ "job_id": job_id, "status": "succeeded", "result": result }),
            Self::Failed { job_id, error } => json!({ "job_id": job_id, "status": "failed", "error": error }),
            Self::Running { job_id } => json!({ "job_id": job_id, "status": "running" }),
        }
    }
}

/// Why a node job could not be started.
#[derive(Debug, thiserror::Error)]
pub enum NodeJobError {
    /// The command is not one the job runs (a 400 in the API).
    #[error("{0}")]
    BadCommand(String),
    #[error(transparent)]
    Domain(#[from] DomainError),
}

/// Runs commands on nodes as jobs.
#[async_trait]
pub trait NodeJobs: Send + Sync + std::fmt::Debug {
    /// Submits `job` and waits up to its `wait` for the answer. A node whose
    /// agent holds no link to this server is given only a short grace.
    async fn run(&self, job: NodeJob) -> Result<NodeJobOutcome, NodeJobError>;
}
