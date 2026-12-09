//! Limits, check references and what the helper answers.

use std::time::Duration;

use forge_catalog::apps::valid_slug;
use forge_catalog::health::Purpose;
use serde::{Deserialize, Serialize};

/// Command checks running at once on this node.
pub const MAX_RUNNING: usize = 4;
/// Command checks of one app running at once.
pub const MAX_PER_APP: usize = 2;
/// How long a check waits for a free place before it is turned away.
pub const QUEUE_WAIT: Duration = Duration::from_secs(2);
/// A stored policy older than this is not run: Forge sends the policy of
/// an app with command checks again every 10 minutes, so three sendings
/// were missed.
pub const MAX_POLICY_AGE: Duration = Duration::from_secs(30 * 60);
/// Longest output detail of a failed run that leaves the helper, in bytes.
pub const MAX_DETAIL: usize = 160;
/// Largest stored policy read back (30 checks of scripts and arguments).
pub(crate) const MAX_STORED: u64 = 16 * 1024 * 1024;

/// One check of one app, by reference: what the agent may ask the helper
/// to run. No command, arguments or script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckRef {
    pub environment: String,
    pub app: String,
    pub purpose: Purpose,
    pub check: String,
    /// The policy revision the agent runs; the helper refuses another one
    /// than it holds.
    pub revision: i64,
}

/// A reference that names no app or check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RefError {
    #[error("invalid app name")]
    App,
    #[error("invalid check name")]
    Check,
}

impl CheckRef {
    pub fn validate(&self) -> Result<(), RefError> {
        if !valid_slug(&self.environment, 40) || !valid_slug(&self.app, 40) {
            return Err(RefError::App);
        }

        if !forge_catalog::health::valid_check_name(&self.check) {
            return Err(RefError::Check);
        }

        Ok(())
    }

    /// `<environment>/<app>/<purpose>/<check>`: the check in logs and locks.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{}/{}/{}/{}", self.environment, self.app, self.purpose.as_str(), self.check)
    }
}

/// Why the helper did not run a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The helper holds no signed policy for the app.
    NoPolicy,
    /// The helper holds another revision than the agent asked for.
    StalePolicy,
    /// The helper has not heard of the policy for [`MAX_POLICY_AGE`].
    PolicyExpired,
    /// The signed policy has no enabled command check of that name.
    NoSuchCheck,
    /// Native app: its account or folder is missing or not Forge's.
    NoAccount,
    /// Native app: the kernel does not enforce Landlock with truncate
    /// control (ABI 3).
    NotConfined,
    /// Native app: no cgroup v2 with process and memory limits to hold
    /// the run.
    NotContained,
    /// The worker did not start or did not answer as expected.
    WorkerFailed,
    /// Container app: Docker is not reachable.
    NoDocker,
    /// Container app: the container of that name is not Forge's for the app.
    ForeignContainer,
    /// Not a Linux node, or an app runtime that has no checks.
    Unsupported,
    /// The previous run of this check has not ended.
    Busy,
    /// No place became free in [`QUEUE_WAIT`], or this check was started
    /// less than a period ago: try the next period.
    Throttled,
}

impl Refusal {
    /// The sentence reported with the check (the console shows it).
    #[must_use]
    pub const fn detail(self) -> &'static str {
        match self {
            Self::NoPolicy => "this node's helper has no signed policy for the service yet",
            Self::StalePolicy => "this node's helper holds another policy revision; waiting for the current one",
            Self::PolicyExpired => {
                "this node's helper has not received the policy from Forge for 30 minutes; waiting for it"
            }
            Self::NoSuchCheck => "the signed policy on this node has no such command check",
            Self::NoAccount => "the service's own account or folder is missing on this node; deploy it again",
            Self::NotConfined => {
                "this node can't confine command checks (its kernel does not enforce Landlock ABI 3 or later)"
            }
            Self::NotContained => {
                "this node can't contain command checks (no cgroup v2 with the pids and memory controllers)"
            }
            Self::WorkerFailed => "the confined check worker could not start on this node",
            Self::NoDocker => "Docker is not reachable on this node",
            Self::ForeignContainer => "the container of that name on this node is not Forge's for this service",
            Self::Unsupported => "command checks need a Linux node and a service or container service",
            Self::Busy => "the previous run of this check has not ended",
            Self::Throttled => "too many command checks are running on this node",
        }
    }

    /// Whether the node will keep refusing until someone changes it (its
    /// kernel, its OS, the app's account). The other refusals pass on
    /// their own: a startup check waits for them.
    #[must_use]
    pub const fn permanent(self) -> bool {
        matches!(
            self,
            Self::NoAccount | Self::NotConfined | Self::NotContained | Self::ForeignContainer | Self::Unsupported
        )
    }
}

/// What the helper answers for one [`CheckRef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExecResult {
    /// The command ran to its end. `passed`: its exit code is one the
    /// policy expects. `output` is empty unless the check asks for the
    /// output of failed runs (`show_output`).
    Exited {
        code: i32,
        passed: bool,
        #[serde(default)]
        output: String,
    },
    /// A signal ended the command.
    Signaled {
        signal: i32,
    },
    /// The check's timeout ended it.
    TimedOut,
    /// The command could not be started (not found, not executable).
    StartFailed {
        detail: String,
    },
    /// Container app: the container is not running.
    NotRunning,
    Refused {
        why: Refusal,
    },
}

/// Why the helper did not take a policy.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("invalid app name")]
    InvalidName,
    #[error("invalid health policy: {field}: {message}")]
    InvalidPolicy { field: String, message: String },
    /// Forge issued this command before the one the helper already holds.
    #[error("the helper holds a newer health policy for this service")]
    Older,
    #[error("{0}")]
    Io(String),
}

/// What the helper answers for a stored policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub stored: bool,
    pub revision: i64,
    pub command_checks: usize,
}
