//! The updates feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type.
//! `From<UpdatesError> for AgentError` gives it the same kind it had then,
//! and `From<UpdatesError> for CommandError` the same refusal code, so the
//! control plane, the helper socket and the CLI see no change.

use std::io;
use std::path::Path;
use std::process::ExitStatus;

use forge_proto::messages::RefusalCode;

use super::self_update::DRY_RUN_LIMIT;
use crate::error::AgentError;
use crate::executor::CommandError;

/// A refused or failed agent self-update, rollback or confirmation.
#[derive(Debug, thiserror::Error)]
pub enum UpdatesError {
    /// A SHA-256 in the signed command is not 64 hex digits.
    #[error("invalid checksums")]
    BadChecksums,
    /// The command names an architecture Forge does not ship.
    #[error("unsupported architecture")]
    UnsupportedArch,
    /// The version is empty, too long or has characters a version has not.
    #[error("invalid version")]
    BadVersion,
    /// The download base is not a URL.
    #[error("invalid download base")]
    BadDownloadBase,
    /// The download base is not http(s), has no host or has a query.
    #[error("download base must be an http(s) URL without a query")]
    DownloadBaseNotHttp,
    /// systemd does not supervise the agent (refusal `unsupported`).
    #[error("self-update needs systemd on this node; reinstall the agent instead")]
    NoSystemd,
    /// `curl` is not installed (refusal `unsupported`).
    #[error("self-update needs curl on this node; install curl")]
    NoCurl,
    /// Another update holds the update lock (refusal `busy`).
    #[error("another agent update is running on this node")]
    Busy,
    /// The version is older than this agent's (refusal `downgrade`).
    #[error("{version} is older than {current}: not installed without allow_downgrade")]
    Downgrade { version: String, current: &'static str },
    /// `curl` could not be started.
    #[error("curl: {0}")]
    Curl(#[source] io::Error),
    /// `curl` failed; `stderr` is what it reported.
    #[error("download failed: {stderr}")]
    DownloadFailed { stderr: String },
    /// A downloaded binary does not hash to the signed checksum.
    #[error("checksum mismatch: nothing was installed")]
    ChecksumMismatch,
    /// The staged binary could not be started or waited for.
    #[error("dry run: {0}")]
    DryRun(#[source] io::Error),
    /// The staged binary did not print its version in time.
    #[error("dry run: {bin} did not answer within {:?}", DRY_RUN_LIMIT)]
    DryRunTimedOut { bin: String },
    /// The staged binary exited with an error.
    #[error("dry run: {bin} exited with {status}")]
    DryRunFailed { bin: String, status: ExitStatus },
    /// The staged binary reports another version than the signed one.
    #[error("the new {name} reports `{reported}`, expected {want}: nothing was installed")]
    WrongVersion { name: String, reported: String, want: String },
    /// The installed copy does not hash to the signed checksum.
    #[error("{new}: the copy does not match the checksum")]
    CopyMismatch { new: String },
    /// The current binary could not be kept as `.prev`.
    #[error("backup {dst}: {source}")]
    Backup { dst: String, source: io::Error },
    /// A file or folder of the update could not be read or written.
    #[error("{path}: {source}")]
    File { path: String, source: io::Error },
    /// A private state folder is not a directory (a file or a link).
    #[error("{dir} is not a directory")]
    NotADirectory { dir: String },
    /// A private state folder belongs to another user.
    #[error("{dir} is not owned by root")]
    NotOwnedByRoot { dir: String },
    /// The system has no randomness for a temporary file name.
    #[error("no randomness for a temporary name")]
    NoRandomness,
    /// `systemd-run` could not be started.
    #[error("systemd-run: {0}")]
    RestartSpawn(#[source] io::Error),
    /// `systemd-run` failed; `stderr` is what it reported.
    #[error("systemd-run failed: {stderr}")]
    RestartFailed { stderr: String },
    /// A file operation failed; the message is the system's.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A marker did not encode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// An error from another part of the agent, as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

impl UpdatesError {
    /// An I/O failure on `path`, reported as `"{path}: {source}"`.
    pub(crate) fn file(path: &Path, source: io::Error) -> Self {
        Self::File { path: path.display().to_string(), source }
    }
}

/// A result whose error is an [`UpdatesError`].
pub type UpdatesResult<T> = Result<T, UpdatesError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's. The refusals and the download and verification failures
/// reached the helper only as a `CommandError`; their kind follows the
/// refusal code (`Failed` without one).
impl From<UpdatesError> for AgentError {
    fn from(e: UpdatesError) -> Self {
        use UpdatesError as U;

        let text = e.to_string();

        match e {
            U::Io(e) => Self::Io(e),
            U::Json(e) => Self::Json(e),
            U::Agent(e) => e,
            U::File { path, source } => Self::IoAt { context: path, source },
            U::BadChecksums | U::BadVersion | U::BadDownloadBase | U::DownloadBaseNotHttp => Self::Invalid(text),
            U::UnsupportedArch | U::NoSystemd | U::NoCurl => Self::Unsupported(text),
            U::Busy => Self::Busy(text),
            U::Downgrade { .. } | U::NotADirectory { .. } | U::NotOwnedByRoot { .. } => Self::Denied(text),
            U::RestartFailed { .. } => Self::Tool(text),
            U::Curl(_)
            | U::DownloadFailed { .. }
            | U::ChecksumMismatch
            | U::DryRun(_)
            | U::DryRunTimedOut { .. }
            | U::DryRunFailed { .. }
            | U::WrongVersion { .. }
            | U::CopyMismatch { .. }
            | U::Backup { .. }
            | U::NoRandomness
            | U::RestartSpawn(_) => Self::Failed(text),
        }
    }
}

/// The helper's answer to `update_agent`: the text, and the refusal code the
/// control plane acts on (`unsupported`, `busy`, `downgrade`).
impl From<UpdatesError> for CommandError {
    fn from(e: UpdatesError) -> Self {
        use UpdatesError as U;

        let code = match &e {
            U::NoSystemd | U::NoCurl => Some(RefusalCode::Unsupported),
            U::Busy => Some(RefusalCode::Busy),
            U::Downgrade { .. } => Some(RefusalCode::Downgrade),
            U::BadChecksums
            | U::UnsupportedArch
            | U::BadVersion
            | U::BadDownloadBase
            | U::DownloadBaseNotHttp
            | U::Curl(_)
            | U::DownloadFailed { .. }
            | U::ChecksumMismatch
            | U::DryRun(_)
            | U::DryRunTimedOut { .. }
            | U::DryRunFailed { .. }
            | U::WrongVersion { .. }
            | U::CopyMismatch { .. }
            | U::Backup { .. }
            | U::File { .. }
            | U::NotADirectory { .. }
            | U::NotOwnedByRoot { .. }
            | U::NoRandomness
            | U::RestartSpawn(_)
            | U::RestartFailed { .. }
            | U::Io(_)
            | U::Json(_)
            | U::Agent(_) => None,
        };

        Self { message: e.to_string(), code }
    }
}

#[cfg(test)]
mod tests;
