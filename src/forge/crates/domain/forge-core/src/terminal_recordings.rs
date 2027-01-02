//! Recordings of what terminals showed (D-337). Only output and size
//! changes: what somebody types can be a password.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{DomainError, DomainResult, ServerId, Timestamp, WorkspaceId};

/// The setting that keeps [`RecordingPolicy`].
pub const RECORDING_SETTING: &str = "remote_access.recordings";

/// The most output kept of one shell, in bytes.
pub const MOST_RECORDED: u64 = 20 * 1024 * 1024;
/// The most output kept of one command whose rule says to keep it.
pub const MOST_OUTPUT: u64 = 256 * 1024;
/// The space all recordings may take, in GB, until somebody changes it.
const DEFAULT_MAX_GB: u32 = 10;
/// The most that can be set.
const LARGEST_MAX_GB: u32 = 10_000;

const fn default_max_gb() -> u32 {
    DEFAULT_MAX_GB
}

/// Which shells are recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordWhere {
    Nowhere,
    /// On nodes with something of a protected environment.
    Protected,
    Everywhere,
}

impl RecordWhere {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nowhere => "nowhere",
            Self::Protected => "protected",
            Self::Everywhere => "everywhere",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Nowhere, Self::Protected, Self::Everywhere].into_iter().find(|w| w.as_str() == s)
    }
}

/// What is recorded, and for how long it is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingPolicy {
    pub record: RecordWhere,
    /// Days a recording is kept.
    pub keep_days: u32,
    /// Whether a shell that cannot be recorded is refused.
    pub required: bool,
    /// The space all recordings may take, in GB; the oldest make room.
    /// Settings saved before 0.1.7 do not have it.
    #[serde(default = "default_max_gb")]
    pub max_gb: u32,
}

impl Default for RecordingPolicy {
    fn default() -> Self {
        Self { record: RecordWhere::Protected, keep_days: 30, required: false, max_gb: DEFAULT_MAX_GB }
    }
}

impl RecordingPolicy {
    pub fn check(self) -> DomainResult<Self> {
        if !(1..=365).contains(&self.keep_days) {
            return Err(DomainError::Invalid("keep_days: 1 to 365".into()));
        }

        if !(1..=LARGEST_MAX_GB).contains(&self.max_gb) {
            return Err(DomainError::Invalid(format!("max_gb: 1 to {LARGEST_MAX_GB}")));
        }

        Ok(self)
    }

    /// The space all recordings may take, in bytes.
    #[must_use]
    pub const fn max_bytes(self) -> u64 {
        self.max_gb as u64 * 1024 * 1024 * 1024
    }
}

/// Why a recording does not hold everything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingCut {
    /// It reached the most that is kept.
    TooLarge,
    /// It could not be written.
    Failed,
    /// The server stopped before the terminal ended.
    ServerStopped,
}

impl RecordingCut {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::Failed => "failed",
            Self::ServerStopped => "server_stopped",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::TooLarge, Self::Failed, Self::ServerStopped].into_iter().find(|c| c.as_str() == s)
    }
}

/// One recording. Its content is a file, encrypted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalRecording {
    /// The terminal session it is of.
    pub session: String,
    pub workspace_id: WorkspaceId,
    pub server_id: ServerId,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    /// Output recorded, in bytes.
    pub bytes: u64,
    /// Pieces in the file; a file with fewer was changed or cut.
    pub parts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<RecordingCut>,
    /// When it is deleted.
    pub expires_at: Timestamp,
}

/// Stores what is known about recordings.
#[async_trait]
pub trait RecordingRepository: Send + Sync + std::fmt::Debug {
    async fn add_recording(&self, r: &TerminalRecording) -> DomainResult<()>;

    /// Notes how it ended.
    async fn end_recording(
        &self,
        session: &str,
        at: Timestamp,
        size: (u64, u32),
        cut: Option<RecordingCut>,
    ) -> DomainResult<()>;

    /// Those of these sessions that have one.
    async fn recordings(&self, sessions: &[String]) -> DomainResult<Vec<TerminalRecording>>;

    /// Ends those that a stop of the server left open, before `started`.
    async fn end_open_recordings(&self, started: Timestamp) -> DomainResult<()>;

    /// Those whose time passed.
    async fn expired_recordings(&self, now: Timestamp) -> DomainResult<Vec<String>>;

    /// At most `limit` that have ended, those that ended first in front.
    async fn oldest_recordings(&self, limit: u32) -> DomainResult<Vec<TerminalRecording>>;

    async fn remove_recording(&self, session: &str) -> DomainResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_back() {
        for w in [RecordWhere::Nowhere, RecordWhere::Protected, RecordWhere::Everywhere] {
            assert_eq!(RecordWhere::parse(w.as_str()), Some(w));
        }

        assert!(RecordingPolicy { keep_days: 0, ..RecordingPolicy::default() }.check().is_err());
    }
}
