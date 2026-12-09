//! The state of a deployment slot.

use serde::{Deserialize, Serialize};

/// The state of one release copy (slot) of a service on a node. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`SlotState::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum SlotState {
    /// Being started.
    Starting,
    /// Started; health not yet confirmed.
    Started,
    /// Running and healthy.
    Ready,
    /// Failed to start or became unhealthy.
    Failed,
    /// Stopped.
    Stopped,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl SlotState {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Starting => "starting",
            Self::Started => "started",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "starting" => Self::Starting,
            "started" => Self::Started,
            "ready" => Self::Ready,
            "failed" => Self::Failed,
            "stopped" => Self::Stopped,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for SlotState {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<SlotState> for String {
    fn from(status: SlotState) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for SlotState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
