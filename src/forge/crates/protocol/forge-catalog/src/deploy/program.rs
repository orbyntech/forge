//! What the program of a copy is doing, as the node sees it.

use serde::{Deserialize, Serialize};

/// The program of a container or a systemd unit. Agents from 0.1.10 send it
/// with the answers to `deploy` and `probe`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Program {
    Running {
        /// Names this start: another value means that it restarted. `None`
        /// when the node cannot tell.
        run: Option<String>,
    },
    /// It ended, and the node starts it again.
    Restarting { exit_code: i64 },
    /// It ended for good.
    Ended { exit_code: i64 },
}

impl Program {
    /// Names the current start, while it runs.
    #[must_use]
    pub fn run(&self) -> Option<&str> {
        match self {
            Self::Running { run } => run.as_deref(),
            Self::Restarting { .. } | Self::Ended { .. } => None,
        }
    }
}
