//! Requests that other people decide before a command, a shell or more time
//! is given, and the use of break-glass (D-336). Types and ports.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    DomainError, DomainResult, GroupId, ProfileAssignmentId, RemoteRequestId, ServerId, Timestamp, UserId, WorkspaceId,
};

/// The setting that holds [`ApprovalTimes`].
pub const TIMES_SETTING: &str = "remote_access.approval_times";
/// The longest command that can wait for an approval, in bytes: an approver
/// must be able to read it.
pub const LONGEST_REQUEST: usize = 16 * 1024;
/// The most input that can wait with a command, in bytes.
pub const MOST_INPUT: usize = 10 * 1024 * 1024;
/// How long an approved shell may stay open when nobody says, in minutes.
pub const SHELL_MINUTES: u32 = 60;
/// The longest an approved shell may stay open, in minutes.
pub const MOST_SHELL_MINUTES: u32 = 480;
/// The most time a window is extended by, in minutes.
pub const MOST_EXTENSION_MINUTES: u32 = 240;
/// The longest reason or note, in characters.
pub const LONGEST_REASON: usize = 500;

/// What is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    Command,
    Shell,
    /// A shell in a container.
    Container,
    /// More time after an access window closes.
    Extension,
}

impl RequestKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Shell => "shell",
            Self::Container => "container",
            Self::Extension => "extension",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Command, Self::Shell, Self::Container, Self::Extension].into_iter().find(|x| x.as_str() == s)
    }
}

/// Where a request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Pending,
    /// Everybody it needs approved it; it was not used yet.
    Approved,
    /// It started, once.
    Used,
    Denied,
    /// The requester took it back.
    Cancelled,
    /// Nobody answered in time, or it was not used in time.
    Expired,
}

impl RequestStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Used => "used",
            Self::Denied => "denied",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Pending, Self::Approved, Self::Used, Self::Denied, Self::Cancelled, Self::Expired]
            .into_iter()
            .find(|x| x.as_str() == s)
    }
}

/// Approvals one rule asks for. Every need of a request must be met; one
/// person can count for several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Need {
    /// The rule's name when the request was made.
    pub rule: String,
    pub approvers: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
}

/// Exactly what is approved. Any change needs a new request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    pub requester: UserId,
    pub kind: RequestKind,
    /// `None` for an extension.
    pub server_id: Option<ServerId>,
    pub account: String,
    pub container: Option<String>,
    /// SHA-256 of the exact command line.
    pub command_sha256: Option<String>,
    /// SHA-256 of the input; `None`: no input, or a terminal.
    pub stdin_sha256: Option<String>,
    /// Whether a command gets a terminal, where input is typed.
    pub tty: bool,
    /// How long a shell may stay open, or an extension lasts.
    pub minutes: Option<u32>,
    /// The assignment whose window is extended.
    pub assignment: Option<ProfileAssignmentId>,
}

/// One request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRequest {
    pub id: RemoteRequestId,
    pub workspace_id: WorkspaceId,
    #[serde(flatten)]
    pub wanted: Wanted,
    /// SHA-256 over [`Wanted`]: the same request again finds this one.
    #[serde(skip)]
    pub fingerprint: String,
    /// The command with secrets masked.
    pub command: Option<String>,
    pub stdin_bytes: u64,
    pub reason: Option<String>,
    pub needs: Vec<Need>,
    pub status: RequestStatus,
    pub created_at: Timestamp,
    /// When it ends if nobody answers; once approved, when it must be used.
    pub expires_at: Timestamp,
    /// When it was approved, denied, cancelled or expired.
    pub settled_at: Option<Timestamp>,
    pub used_at: Option<Timestamp>,
    /// The terminal session that used it.
    pub session: Option<String>,
}

impl RemoteRequest {
    /// The status now: one whose time passed is expired even before the
    /// housekeeping marks it.
    #[must_use]
    pub fn status_at(&self, now: Timestamp) -> RequestStatus {
        match self.status {
            RequestStatus::Pending | RequestStatus::Approved if self.expires_at <= now => RequestStatus::Expired,
            status => status,
        }
    }
}

/// What one person decided. Each decides once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub request: RemoteRequestId,
    pub approver: UserId,
    pub approve: bool,
    pub note: Option<String>,
    pub at: Timestamp,
}

/// Which requests to list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RequestFilter {
    pub requester: Option<UserId>,
    pub status: Option<RequestStatus>,
    /// At most this many, the newest first.
    pub limit: u32,
}

/// Somebody went past the approvals in an emergency. It stays open until
/// somebody else reviewed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BreakGlass {
    /// The terminal session.
    pub session: String,
    pub workspace_id: WorkspaceId,
    pub server_id: ServerId,
    pub user_id: UserId,
    pub account: String,
    pub kind: RequestKind,
    /// The command with secrets masked; `None` for a shell.
    pub command: Option<String>,
    pub reason: String,
    pub at: Timestamp,
    pub reviewed_by: Option<UserId>,
    pub reviewed_at: Option<Timestamp>,
    pub note: Option<String>,
}

/// How long requests wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalTimes {
    /// Minutes until a request nobody answered ends.
    pub answer_minutes: u32,
    /// Minutes in which an approved request must be used.
    pub use_minutes: u32,
}

impl Default for ApprovalTimes {
    fn default() -> Self {
        Self { answer_minutes: 30, use_minutes: 10 }
    }
}

impl ApprovalTimes {
    pub fn check(self) -> DomainResult<Self> {
        if !(1..=1_440).contains(&self.answer_minutes) || !(1..=240).contains(&self.use_minutes) {
            return Err(DomainError::Invalid("answer_minutes: 1 to 1440; use_minutes: 1 to 240".into()));
        }

        Ok(self)
    }
}

/// A reason or a note somebody typed: trimmed, on one line and not too long.
pub fn checked_reason(text: &str) -> DomainResult<String> {
    let text = text.trim();

    if text.is_empty() || text.chars().count() > LONGEST_REASON || text.chars().any(char::is_control) {
        return Err(DomainError::Invalid(format!(
            "a reason is one line of 1 to {LONGEST_REASON} characters without control characters"
        )));
    }

    Ok(text.to_owned())
}

/// Stores requests, decisions and the use of break-glass.
#[async_trait]
pub trait RemoteRequestRepository: Send + Sync + std::fmt::Debug {
    async fn add_remote_request(&self, r: &RemoteRequest) -> DomainResult<()>;

    async fn get_remote_request(&self, id: RemoteRequestId) -> DomainResult<Option<RemoteRequest>>;

    /// The newest pending or approved request with this fingerprint whose
    /// time has not passed.
    async fn live_remote_request(&self, fingerprint: &str, now: Timestamp) -> DomainResult<Option<RemoteRequest>>;

    async fn remote_requests(&self, filter: &RequestFilter) -> DomainResult<Vec<RemoteRequest>>;

    /// How many requests of this person are waiting for an answer.
    async fn count_pending_requests(&self, requester: UserId, now: Timestamp) -> DomainResult<u32>;

    /// Notes a decision while the request waits. `false`: it no longer
    /// does, or this person decided already.
    async fn add_remote_decision(&self, d: &Decision) -> DomainResult<bool>;

    async fn remote_decisions(&self, requests: &[RemoteRequestId]) -> DomainResult<Vec<Decision>>;

    /// Ends the waiting of a request that is still pending. `false` when it
    /// is not, or its time passed.
    async fn settle_remote_request(
        &self,
        id: RemoteRequestId,
        status: RequestStatus,
        at: Timestamp,
        expires_at: Timestamp,
    ) -> DomainResult<bool>;

    /// Uses an approved request, in one statement: only one caller ever
    /// gets `true`.
    async fn use_remote_request(&self, id: RemoteRequestId, session: &str, now: Timestamp) -> DomainResult<bool>;

    /// Marks the requests whose time passed and returns them.
    async fn expire_remote_requests(&self, now: Timestamp) -> DomainResult<Vec<RemoteRequest>>;

    async fn add_break_glass(&self, b: &BreakGlass) -> DomainResult<()>;

    async fn get_break_glass(&self, session: &str) -> DomainResult<Option<BreakGlass>>;

    /// The newest first; `open`: only those without a review.
    async fn break_glass(&self, open: bool, limit: u32) -> DomainResult<Vec<BreakGlass>>;

    /// `false` when somebody reviewed it already.
    async fn review_break_glass(&self, session: &str, by: UserId, note: &str, at: Timestamp) -> DomainResult<bool>;
}

/// What people hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteEvent {
    /// A request waits for an answer.
    Request,
    /// Somebody used break-glass.
    BreakGlass,
    /// A session that should be recorded is not (D-337).
    Unrecorded,
}

/// Something that needs somebody's attention until it is settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAlarm {
    pub event: RemoteEvent,
    /// The request or the terminal session.
    pub key: String,
    pub workspace_id: WorkspaceId,
    /// `None` when it is about no node in particular.
    pub server_id: Option<ServerId>,
    /// Who caused it.
    pub user_id: UserId,
    /// Who, what and where, without the command: it can hold a secret that
    /// masking missed.
    pub text: String,
}

/// Tells people about requests and break-glass.
#[async_trait]
pub trait RemoteAlarms: Send + Sync + std::fmt::Debug {
    async fn raise(&self, alarm: &RemoteAlarm) -> DomainResult<()>;

    /// It is settled; `why` says how.
    async fn settle(&self, event: RemoteEvent, workspace: WorkspaceId, key: &str, why: &str) -> DomainResult<()>;
}
