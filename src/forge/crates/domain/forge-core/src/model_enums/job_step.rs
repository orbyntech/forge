//! A job step's status.

use serde::{Deserialize, Serialize};

/// Where a job step stands. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`JobStepStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum JobStepStatus {
    /// The step runs.
    Running,
    /// The step finished.
    Succeeded,
    /// The step failed and the job stopped.
    Failed,
    /// The step failed and the job runs it again later.
    Retrying,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl JobStepStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Retrying => "retrying",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "running" => Self::Running,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "retrying" => Self::Retrying,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for JobStepStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<JobStepStatus> for String {
    fn from(status: JobStepStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for JobStepStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
