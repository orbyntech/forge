//! An approval's status.

use serde::{Deserialize, Serialize};

/// Where an approval stands. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`ApprovalStatus::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ApprovalStatus {
    /// Waiting for the person to decide.
    Pending,
    /// Approved; the request runs.
    Approved,
    /// Approved and run.
    Executed,
    /// Approved, but the request failed.
    Failed,
    /// Denied by the person.
    Denied,
    /// Not decided in time.
    Expired,
    /// Its connection went away while it was pending.
    Cancelled,
    /// Claimed to run, but Forge stopped before it recorded the outcome
    /// (D-296). Forge never runs it again.
    Unknown,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl ApprovalStatus {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Executed => "executed",
            Self::Failed => "failed",
            Self::Denied => "denied",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
            Self::Unknown => "unknown",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "pending" => Self::Pending,
            "approved" => Self::Approved,
            "executed" => Self::Executed,
            "failed" => Self::Failed,
            "denied" => Self::Denied,
            "expired" => Self::Expired,
            "cancelled" => Self::Cancelled,
            "unknown" => Self::Unknown,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for ApprovalStatus {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<ApprovalStatus> for String {
    fn from(status: ApprovalStatus) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for ApprovalStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
