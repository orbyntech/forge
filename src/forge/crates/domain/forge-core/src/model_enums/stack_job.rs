//! The operation and service action of a stack job.

use serde::{Deserialize, Serialize};

/// What a stack job does on one node. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`StackJobOp::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum StackJobOp {
    /// Deploy a revision of the stack.
    Deploy,
    /// Start, stop, restart or pull some of its services.
    Service,
    /// Take the stack down on the node.
    Down,
    /// Refresh the reported container state.
    Ps,
    /// Read a service log.
    Logs,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl StackJobOp {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Deploy => "deploy",
            Self::Service => "service",
            Self::Down => "down",
            Self::Ps => "ps",
            Self::Logs => "logs",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "deploy" => Self::Deploy,
            "service" => Self::Service,
            "down" => Self::Down,
            "ps" => Self::Ps,
            "logs" => Self::Logs,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for StackJobOp {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<StackJobOp> for String {
    fn from(status: StackJobOp) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for StackJobOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What the `service` operation of a stack job does to its services. Stored and sent as its name. A
/// stored name this version does not know (written by another version) is
/// kept as [`StackServiceAction::Other`] and written back unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum StackServiceAction {
    /// No action: operations other than `service`.
    None,
    /// Start them.
    Start,
    /// Stop them.
    Stop,
    /// Restart them.
    Restart,
    /// Pull their images.
    Pull,
    /// A name this version does not know, kept as stored.
    Other(String),
}

impl StackServiceAction {
    /// The stored and serialised name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::None => "",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Pull => "pull",
            Self::Other(name) => name,
        }
    }

    /// The status for a stored name; an unknown name is kept as `Other`.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "" => Self::None,
            "start" => Self::Start,
            "stop" => Self::Stop,
            "restart" => Self::Restart,
            "pull" => Self::Pull,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl From<String> for StackServiceAction {
    fn from(name: String) -> Self {
        Self::from_name(&name)
    }
}

impl From<StackServiceAction> for String {
    fn from(status: StackServiceAction) -> Self {
        status.as_str().to_owned()
    }
}

impl std::fmt::Display for StackServiceAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Default for StackServiceAction {
    /// A payload without `action`: no action.
    fn default() -> Self {
        Self::None
    }
}
