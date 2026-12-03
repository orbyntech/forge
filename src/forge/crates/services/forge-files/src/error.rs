//! The service's error type and how node errors map onto it.

/// Why an operation did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    Invalid(String),
    Denied(String),
    /// Needs a session with recent MFA.
    StepUp(String),
    NotFound(String),
    Conflict(String),
    TooLarge(String),
    Busy(String),
    /// The node did not answer (offline, or an old agent).
    Unavailable(String),
    /// The agent does not allow or know the `files` command.
    Outdated,
    /// The node refused for a filesystem reason (link, not a file, ...).
    Node(String),
    Internal(String),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(m)
            | Self::Denied(m)
            | Self::StepUp(m)
            | Self::NotFound(m)
            | Self::Conflict(m)
            | Self::TooLarge(m)
            | Self::Busy(m)
            | Self::Unavailable(m)
            | Self::Node(m)
            | Self::Internal(m) => f.write_str(m),
            Self::Outdated => f.write_str("this node's agent does not support the file explorer; update the agent"),
        }
    }
}

impl std::error::Error for FileError {}

/// Result of a file operation.
pub type FileResult<T> = Result<T, FileError>;

/// Maps a node's refusal to an error.
#[must_use]
pub fn node_error(err: &str) -> FileError {
    if let Some(t) = err.strip_prefix("transport:") {
        return FileError::Unavailable(t.trim().to_owned());
    }

    // An older agent refuses fields it does not know (`parents`, `replace`).
    if err.starts_with("invalid file operation") && err.contains("unknown field") {
        return FileError::Invalid("this node's agent does not support this option yet; update the agent".into());
    }

    if err.starts_with("protected path") || err.contains("permission denied") {
        FileError::Denied(err.to_owned())
    } else if err.contains("was not found") || err.contains("does not exist") {
        FileError::NotFound(err.to_owned())
    } else if err.starts_with("source changed")
        || err.contains("already exists")
        || err.contains("in progress")
        || err.contains("created by someone else")
        || err.contains("now exists")
    {
        FileError::Conflict(err.to_owned())
    } else if err.contains("not allowed by this agent") || err.contains("not supported by this agent") {
        FileError::Outdated
    } else if err.contains("too large") || err.contains("disk is full") || err.contains("not enough free space") {
        FileError::TooLarge(err.to_owned())
    } else {
        FileError::Node(err.to_owned())
    }
}
