//! The telemetry feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type, and
//! `From<TelemetryError> for AgentError` gives it the same kind it had then,
//! so the control plane, the helper socket and the CLI see no change.

use std::io;

use crate::error::AgentError;

/// A refused or failed process action, telemetry poll, log follower or
/// spool upload on this node.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    /// The signed command names a signal Forge does not send.
    #[error("unknown signal `{signal}`")]
    UnknownSignal { signal: String },
    /// The signed command names a priority class Forge does not set.
    #[error("unknown priority class `{class}`")]
    UnknownPriorityClass { class: String },
    /// The signed command names no known process action.
    #[error("unknown process action `{op}`")]
    UnknownAction { op: String },
    /// PID 0 is the kernel's.
    #[error("PID 0 is not a process Forge can act on")]
    PidZero,
    /// Windows has only `term` and `kill`.
    #[error("Windows has no `{signal}` signal; use `term` (End task) or `kill` (End process)")]
    NoSuchWindowsSignal { signal: &'static str },
    /// The nice value is outside -20..=19.
    #[error("nice must be -20 to 19, not {nice}")]
    NiceOutOfRange { nice: i32 },
    /// Windows has priority classes instead.
    #[error("Windows uses priority classes, not nice values")]
    NiceOnWindows,
    /// Only Windows has priority classes.
    #[error("priority classes are for Windows; use nice")]
    ClassOffWindows,
    /// The target PID is not in the process list.
    #[error("process {pid} is not running (refresh the list)")]
    NotRunning { pid: u32 },
    /// The PID now belongs to another process than the one listed.
    #[error("process {0} is no longer the one listed: it exited and the PID was reused (refresh the list)")]
    Stale(u32),
    /// The target is protected; `why` says how.
    #[error("refused: {why}")]
    Protected { why: String },
    /// A process in the target's tree is protected.
    #[error("refused: process {pid} in the tree is protected: {why}")]
    TreeProtected { pid: u32, why: String },
    /// The target exited between the listing and the action.
    #[error("process {pid} exited before Forge acted")]
    ExitedBefore { pid: u32 },
    /// Acting on a descendant failed after others were acted on.
    #[error("{source} (already done for {done:?})")]
    PartlyDone { source: Box<TelemetryError>, done: Vec<u32> },
    /// The PID does not fit the system's PID type.
    #[error("invalid PID {pid}")]
    BadPid { pid: u32 },
    /// The signal could not be sent.
    #[cfg(target_os = "linux")]
    #[error("could not signal process {pid}: {errno}")]
    SignalFailed { pid: u32, errno: rustix::io::Errno },
    /// `setpriority` failed.
    #[cfg(target_os = "linux")]
    #[error("could not change the priority of process {pid}: {errno}")]
    NiceFailed { pid: u32, errno: rustix::io::Errno },
    /// This OS has no process actions.
    #[error("process actions need a Linux or Windows node")]
    NoProcessActions,
    /// Windows: the signal has no Windows equivalent.
    #[error("Windows has no `{signal}` signal; use End task or End process")]
    NoWindowsSignal { signal: &'static str },
    /// Windows: `taskkill` or PowerShell could not be started.
    #[error("could not run {tool}: {source}")]
    ToolMissing { tool: &'static str, source: io::Error },
    /// Windows: `taskkill` failed; `message` is its reason on one line.
    #[error("could not end process {pid}: {message}")]
    EndFailed { pid: u32, message: String },
    /// Windows: PowerShell could not set the class; its reason on one line.
    #[error("could not change the priority of process {pid}: {message}")]
    ClassFailed { pid: u32, message: String },
    /// A poll names more exclude entries than the wire allows.
    #[error("at most {} exclude entries", forge_proto::messages::MAX_CONTAINER_EXCLUDES)]
    TooManyExcludes,
    /// An exclude entry is empty or too long.
    #[error("an exclude entry is 1 to 256 bytes")]
    BadExclude,
    /// Docker's API has no `/events` stream.
    #[error("Docker has no events endpoint")]
    NoEventsEndpoint,
    /// Docker ended the `/events` stream.
    #[error("Docker closed the event stream")]
    EventsClosed,
    /// `journalctl` was started without a pipe for its output.
    #[error("journalctl has no output")]
    NoJournalOutput,
    /// `journalctl -f` ended.
    #[error("journalctl stopped")]
    JournalStopped,
    /// The analytics worker asked for the file again later; its reason.
    #[error("{reason}")]
    UploadDeferred { reason: String },
    /// A Docker stream broke.
    #[error(transparent)]
    Http(#[from] hyper::Error),
    /// A file, pipe or spool operation failed.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Docker's answer did not decode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A blocking task panicked or was cancelled.
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// An error from another part of the agent (Docker's API), as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

/// A result whose error is a [`TelemetryError`].
pub type TelemetryResult<T> = Result<T, TelemetryError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<TelemetryError> for AgentError {
    fn from(e: TelemetryError) -> Self {
        use TelemetryError as T;

        let text = e.to_string();

        match e {
            T::Http(e) => Self::Http(e),
            T::Io(e) => Self::Io(e),
            T::Json(e) => Self::Json(e),
            T::Join(e) => Self::Join(e),
            T::Agent(e) => e,
            T::UnknownSignal { .. }
            | T::UnknownPriorityClass { .. }
            | T::UnknownAction { .. }
            | T::PidZero
            | T::NiceOutOfRange { .. }
            | T::BadPid { .. }
            | T::TooManyExcludes
            | T::BadExclude => Self::Invalid(text),
            T::NoSuchWindowsSignal { .. }
            | T::NiceOnWindows
            | T::ClassOffWindows
            | T::NoProcessActions
            | T::NoWindowsSignal { .. }
            | T::ToolMissing { .. } => Self::Unsupported(text),
            T::NotRunning { .. } | T::Stale(_) | T::ExitedBefore { .. } => Self::NotFound(text),
            T::Protected { .. } | T::TreeProtected { .. } => Self::Denied(text),
            T::EndFailed { .. } | T::ClassFailed { .. } => Self::Tool(text),
            #[cfg(target_os = "linux")]
            T::SignalFailed { .. } | T::NiceFailed { .. } => Self::Failed(text),
            T::PartlyDone { .. }
            | T::NoEventsEndpoint
            | T::EventsClosed
            | T::NoJournalOutput
            | T::JournalStopped
            | T::UploadDeferred { .. } => Self::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::seen;

    /// Every variant reaches the control plane with the kind and text the
    /// agent reported before the feature had its own type.
    #[test]
    fn each_variant_keeps_its_kind_and_text() {
        let io_err = || io::Error::from_raw_os_error(2);
        let gone = io_err().to_string();
        let json = || serde_json::from_str::<u8>("x").unwrap_err();
        let bad_json = json().to_string();
        let s = String::from;
        let stale = "process 9 is no longer the one listed: it exited and the PID was reused (refresh the list)";

        let cases: Vec<(TelemetryError, &str, String)> = vec![
            (TelemetryError::UnknownSignal { signal: s("usr1") }, "Invalid", s("unknown signal `usr1`")),
            (TelemetryError::UnknownPriorityClass { class: s("max") }, "Invalid", s("unknown priority class `max`")),
            (TelemetryError::UnknownAction { op: s("pause") }, "Invalid", s("unknown process action `pause`")),
            (TelemetryError::PidZero, "Invalid", s("PID 0 is not a process Forge can act on")),
            (
                TelemetryError::NoSuchWindowsSignal { signal: "hup" },
                "Unsupported",
                s("Windows has no `hup` signal; use `term` (End task) or `kill` (End process)"),
            ),
            (TelemetryError::NiceOutOfRange { nice: 40 }, "Invalid", s("nice must be -20 to 19, not 40")),
            (TelemetryError::NiceOnWindows, "Unsupported", s("Windows uses priority classes, not nice values")),
            (TelemetryError::ClassOffWindows, "Unsupported", s("priority classes are for Windows; use nice")),
            (TelemetryError::NotRunning { pid: 9 }, "NotFound", s("process 9 is not running (refresh the list)")),
            (TelemetryError::Stale(9), "NotFound", s(stale)),
            (
                TelemetryError::Protected { why: s("PID 1 is the init system") },
                "Denied",
                s("refused: PID 1 is the init system"),
            ),
            (
                TelemetryError::TreeProtected { pid: 35, why: s("`kworker` is a kernel thread") },
                "Denied",
                s("refused: process 35 in the tree is protected: `kworker` is a kernel thread"),
            ),
            (TelemetryError::ExitedBefore { pid: 9 }, "NotFound", s("process 9 exited before Forge acted")),
            (
                TelemetryError::PartlyDone { source: Box::new(TelemetryError::Stale(9)), done: vec![7, 8] },
                "Failed",
                format!("{stale} (already done for [7, 8])"),
            ),
            (TelemetryError::BadPid { pid: u32::MAX }, "Invalid", s("invalid PID 4294967295")),
            (TelemetryError::NoProcessActions, "Unsupported", s("process actions need a Linux or Windows node")),
            (
                TelemetryError::NoWindowsSignal { signal: "int" },
                "Unsupported",
                s("Windows has no `int` signal; use End task or End process"),
            ),
            (
                TelemetryError::ToolMissing { tool: "taskkill", source: io_err() },
                "Unsupported",
                format!("could not run taskkill: {gone}"),
            ),
            (
                TelemetryError::EndFailed { pid: 9, message: s("Access is denied.") },
                "Tool",
                s("could not end process 9: Access is denied."),
            ),
            (
                TelemetryError::ClassFailed { pid: 9, message: s("exit code Some(1)") },
                "Tool",
                s("could not change the priority of process 9: exit code Some(1)"),
            ),
            (TelemetryError::TooManyExcludes, "Invalid", s("at most 64 exclude entries")),
            (TelemetryError::BadExclude, "Invalid", s("an exclude entry is 1 to 256 bytes")),
            (TelemetryError::NoEventsEndpoint, "Failed", s("Docker has no events endpoint")),
            (TelemetryError::EventsClosed, "Failed", s("Docker closed the event stream")),
            (TelemetryError::NoJournalOutput, "Failed", s("journalctl has no output")),
            (TelemetryError::JournalStopped, "Failed", s("journalctl stopped")),
            (TelemetryError::UploadDeferred { reason: s("status 503") }, "Failed", s("status 503")),
            (TelemetryError::Io(io_err()), "Io", gone.clone()),
            (TelemetryError::Json(json()), "Json", bad_json),
            (TelemetryError::Agent(AgentError::tool("Docker: gone")), "Tool", s("Docker: gone")),
        ];

        #[cfg(target_os = "linux")]
        let cases = {
            let mut all = cases;
            all.extend([
                (
                    TelemetryError::SignalFailed { pid: 9, errno: rustix::io::Errno::PERM },
                    "Failed",
                    format!("could not signal process 9: {}", rustix::io::Errno::PERM),
                ),
                (
                    TelemetryError::NiceFailed { pid: 9, errno: rustix::io::Errno::ACCESS },
                    "Failed",
                    format!("could not change the priority of process 9: {}", rustix::io::Errno::ACCESS),
                ),
            ]);

            all
        };

        for (e, kind, text) in cases {
            assert_eq!(e.to_string(), text);
            assert_eq!(seen(e), (kind, text));
        }
    }

    /// A panicked blocking task passes through as the agent's join error.
    #[tokio::test]
    async fn join_errors_pass_through() {
        let join = tokio::task::spawn_blocking(|| panic!("boom")).await.unwrap_err();
        let text = join.to_string();

        assert_eq!(seen(TelemetryError::from(join)), ("Join", text));
    }
}
