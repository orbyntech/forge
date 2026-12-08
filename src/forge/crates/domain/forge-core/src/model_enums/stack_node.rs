//! The status of a stack's part on one node.

use serde::{Deserialize, Serialize};

/// The status of a stack's part on one node. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`StackNodeStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum StackNodeStatus {
    /// Not deployed yet.
    Pending,
    /// A deploy is running.
    Deploying,
    /// The last deploy finished (it may have reported an error).
    Deployed,
    /// The last operation failed.
    Failed,
    /// The part is being taken down.
    Removing,
    /// Services are being stopped.
    Stopping,
    /// Services are being started or restarted.
    Starting,
    /// Images are being pulled.
    Pulling,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl StackNodeStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Deploying => "deploying",
            Self::Deployed => "deployed",
            Self::Failed => "failed",
            Self::Removing => "removing",
            Self::Stopping => "stopping",
            Self::Starting => "starting",
            Self::Pulling => "pulling",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "pending" => Self::Pending,
            "deploying" => Self::Deploying,
            "deployed" => Self::Deployed,
            "failed" => Self::Failed,
            "removing" => Self::Removing,
            "stopping" => Self::Stopping,
            "starting" => Self::Starting,
            "pulling" => Self::Pulling,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for StackNodeStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<StackNodeStatus> for String {
    fn from(status: StackNodeStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for StackNodeStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
