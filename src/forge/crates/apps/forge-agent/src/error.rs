//! The agent's error type (code-quality R1).
//!
//! The message of every variant is the text the agent reported before it had
//! a typed error: the control plane, the helper socket and the CLI see the
//! same bytes. The variant says what kind of failure it is, so code can
//! branch on the kind instead of on the text.

use std::io;

/// A failed operation on this node.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    /// What the command names does not exist on this node.
    #[error("{0}")]
    NotFound(String),
    /// The target already exists.
    #[error("{0}")]
    Exists(String),
    /// Refused by policy or by the operating system's permissions.
    #[error("{0}")]
    Denied(String),
    /// The node cannot do this: the platform, a missing engine or tool.
    #[error("{0}")]
    Unsupported(String),
    /// The command or its input is invalid.
    #[error("{0}")]
    Invalid(String),
    /// The node is busy with other work; try again later.
    #[error("{0}")]
    Busy(String),
    /// An external program failed; the message holds what it reported.
    #[error("{0}")]
    Tool(String),
    /// An I/O call failed while working on `context` (usually a path).
    #[error("{context}: {source}")]
    IoAt {
        context: String,
        #[source]
        source: io::Error,
    },
    /// An I/O call failed; the message is the system's.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A JSON value did not encode or decode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An HTTP exchange failed.
    #[error(transparent)]
    Http(#[from] hyper::Error),
    /// An HTTP request could not be built.
    #[error(transparent)]
    HttpRequest(#[from] http::Error),
    /// An archive could not be written.
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    /// A key or certificate request could not be made.
    #[cfg(unix)]
    #[error(transparent)]
    Cert(#[from] rcgen::Error),
    /// A system call failed; the message is the system's.
    #[cfg(unix)]
    #[error(transparent)]
    Os(#[from] rustix::io::Errno),
    /// A D-Bus call (systemd) failed.
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Bus(Box<zbus::Error>),
    /// A D-Bus method or property (systemd) returned an error.
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    BusCall(Box<zbus::fdo::Error>),
    /// The control plane's key pins could not be read or changed.
    #[error(transparent)]
    Pin(#[from] crate::pins::PinError),
    /// A blocking task panicked or was cancelled.
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// Any other failure.
    #[error("{0}")]
    Failed(String),
}

/// A result whose error is an [`AgentError`].
pub type AgentResult<T> = Result<T, AgentError>;

impl AgentError {
    /// An I/O failure on `context`, reported as `"{context}: {e}"`.
    #[must_use]
    pub fn io(context: impl Into<String>, source: io::Error) -> Self {
        Self::IoAt { context: context.into(), source }
    }

    /// An invalid command or input.
    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    /// Something that does not exist on this node.
    #[must_use]
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    /// A target that already exists.
    #[must_use]
    pub fn exists(message: impl Into<String>) -> Self {
        Self::Exists(message.into())
    }

    /// A refusal by policy or permissions.
    #[must_use]
    pub fn denied(message: impl Into<String>) -> Self {
        Self::Denied(message.into())
    }

    /// The node is busy.
    #[must_use]
    pub fn busy(message: impl Into<String>) -> Self {
        Self::Busy(message.into())
    }

    /// A failure of another kind.
    #[must_use]
    pub fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    /// Something the node cannot do.
    #[must_use]
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported(message.into())
    }

    /// A failed external program.
    #[must_use]
    pub fn tool(message: impl Into<String>) -> Self {
        Self::Tool(message.into())
    }

    /// The same kind with its message rewritten by `f` (to redact a secret
    /// or reword it). Kinds without their own text become `Failed`.
    #[must_use]
    pub fn map_text(self, f: impl FnOnce(&str) -> String) -> Self {
        let text = f(&self.to_string());

        match self {
            Self::NotFound(_) => Self::NotFound(text),
            Self::Exists(_) => Self::Exists(text),
            Self::Denied(_) => Self::Denied(text),
            Self::Unsupported(_) => Self::Unsupported(text),
            Self::Invalid(_) => Self::Invalid(text),
            Self::Busy(_) => Self::Busy(text),
            Self::Tool(_) => Self::Tool(text),
            _ => Self::Failed(text),
        }
    }
}

#[cfg(test)]
impl AgentError {
    /// The variant's name, for tests that pin the kind a feature reports.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "NotFound",
            Self::Exists(_) => "Exists",
            Self::Denied(_) => "Denied",
            Self::Unsupported(_) => "Unsupported",
            Self::Invalid(_) => "Invalid",
            Self::Busy(_) => "Busy",
            Self::Tool(_) => "Tool",
            Self::IoAt { .. } => "IoAt",
            Self::Io(_) => "Io",
            Self::Json(_) => "Json",
            Self::Join(_) => "Join",
            Self::Failed(_) => "Failed",
            _ => "Other",
        }
    }
}

/// The kind and text of an error as the control plane receives it.
#[cfg(test)]
pub(crate) fn seen(e: impl Into<AgentError>) -> (&'static str, String) {
    let e = e.into();

    (e.kind(), e.to_string())
}

/// Boxed: D-Bus errors are large, and every result carries the error type.
#[cfg(target_os = "linux")]
impl From<zbus::Error> for AgentError {
    fn from(e: zbus::Error) -> Self {
        Self::Bus(Box::new(e))
    }
}

#[cfg(target_os = "linux")]
impl From<zbus::fdo::Error> for AgentError {
    fn from(e: zbus::fdo::Error) -> Self {
        Self::BusCall(Box::new(e))
    }
}

/// The message as the wire and the helper socket carry it, for code that
/// still reports errors as text.
impl From<AgentError> for String {
    fn from(e: AgentError) -> Self {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The messages are the ones the agent sent as plain strings before.
    #[test]
    fn messages_are_the_text_as_before() {
        let text = "Nginx is not installed on this node (App Store → Nginx)";
        let kinds = [
            AgentError::NotFound(text.into()),
            AgentError::Exists(text.into()),
            AgentError::Denied(text.into()),
            AgentError::Unsupported(text.into()),
            AgentError::Invalid(text.into()),
            AgentError::Busy(text.into()),
            AgentError::Tool(text.into()),
            AgentError::Failed(text.into()),
        ];

        for e in kinds {
            assert_eq!(e.to_string(), text);
            assert_eq!(String::from(e), text);
        }

        let io = || io::Error::new(io::ErrorKind::NotFound, "No such file or directory (os error 2)");
        let path = "/etc/nginx/sites-enabled/a.conf";
        assert_eq!(AgentError::io(path, io()).to_string(), format!("{path}: {}", io()));
        assert_eq!(AgentError::from(io()).to_string(), io().to_string());

        #[cfg(unix)]
        assert_eq!(AgentError::from(rustix::io::Errno::NOENT).to_string(), rustix::io::Errno::NOENT.to_string());

        let secret = AgentError::Tool("join failed: token SWMTKN-1-abc".into());
        let redacted = secret.map_text(|t| t.replace("SWMTKN-1-abc", "<token>"));
        assert!(matches!(&redacted, AgentError::Tool(t) if t == "join failed: token <token>"));
        let io = AgentError::io("/x", io::Error::other("boom")).map_text(|t| t.to_uppercase());
        assert_eq!(io.to_string(), "/X: BOOM");

        let json = serde_json::from_str::<u8>("x").unwrap_err();
        let expected = json.to_string();
        assert_eq!(AgentError::from(json).to_string(), expected);
    }
}
