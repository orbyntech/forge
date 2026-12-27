//! The terminals people open through Forge and the commands they run there
//! (D-325). Types and ports; no I/O.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::activity::NamedRef;
use crate::{DomainResult, ServerId, Timestamp, UserId, WorkspaceId};

/// Most sessions or commands in one page.
pub const MAX_PAGE: u32 = 500;

/// How a terminal was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    /// A shell on a node.
    Terminal,
    /// A shell in a container.
    Container,
    /// One command on a node, without a terminal.
    Exec,
}

impl SessionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            SessionKind::Terminal => "terminal",
            SessionKind::Container => "container",
            SessionKind::Exec => "exec",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Terminal, Self::Container, Self::Exec].into_iter().find(|k| k.as_str() == s)
    }
}

/// One terminal somebody opened. Names are the ones it had then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSession {
    pub id: String,
    pub workspace_id: WorkspaceId,
    pub user_id: UserId,
    pub person: String,
    pub kind: SessionKind,
    /// `console` or `cli`.
    pub client: String,
    pub node: NamedRef,
    /// The account on the node; empty for a container shell through the agent.
    pub login: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// The service (or stack) the container belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<NamedRef>,
    /// The container's environment, or every environment that runs on the node.
    pub environments: Vec<NamedRef>,
    /// Whether the node records commands.
    pub recorded: bool,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
}

/// One command run in a terminal. Secrets were masked on the node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCommand {
    pub id: String,
    pub session_id: String,
    pub at: Timestamp,
    pub command: String,
    pub directory: String,
    /// The account it ran as.
    pub account: String,
    /// Somebody typed it; otherwise another command started it.
    pub typed: bool,
    pub truncated: bool,
    /// Commands left out before this one.
    pub skipped: u32,
}

/// A command with its terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRow {
    #[serde(flatten)]
    pub command: TerminalCommand,
    pub session: TerminalSession,
}

/// Which sessions or commands to list. `None`: all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandLogFilter {
    pub workspace: Option<WorkspaceId>,
    pub user: Option<UserId>,
    pub server: Option<ServerId>,
    pub session: Option<String>,
    /// An environment's id.
    pub environment: Option<String>,
    pub kind: Option<SessionKind>,
    /// Text in the command, in any case. Commands only.
    pub text: Option<String>,
    /// Leave out what other commands started. Commands only.
    pub typed: bool,
    pub since: Option<Timestamp>,
    pub until: Option<Timestamp>,
    /// Older than this (time and id): the next page.
    pub before: Option<(Timestamp, String)>,
}

/// Stores terminals and their commands.
#[async_trait]
pub trait CommandLogRepository: Send + Sync + std::fmt::Debug {
    async fn add_session(&self, s: &TerminalSession) -> DomainResult<()>;
    /// Saves what became known of its container after it was opened.
    async fn set_session_place(&self, s: &TerminalSession) -> DomainResult<()>;
    async fn end_session(&self, id: &str, at: Timestamp) -> DomainResult<()>;
    /// Ends every open session that started before `at`, when the server
    /// started: the restart closed them.
    async fn end_sessions_before(&self, at: Timestamp) -> DomainResult<u64>;
    async fn get_session(&self, id: &str) -> DomainResult<Option<TerminalSession>>;
    /// Newest first.
    async fn sessions(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<TerminalSession>>;
    /// Stores the command unless it is stored already. Returns whether it is new.
    async fn add_command(&self, c: &TerminalCommand) -> DomainResult<bool>;
    /// Newest first.
    async fn commands(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<CommandRow>>;
    /// Deletes commands and ended sessions older than `before`.
    async fn sweep_commands(&self, before: Timestamp) -> DomainResult<u64>;
}

/// Hears of terminals and commands as they happen: the alert rules.
#[async_trait]
pub trait TerminalWatcher: Send + Sync + std::fmt::Debug {
    async fn opened(&self, s: &TerminalSession) -> DomainResult<()>;
    async fn ran(&self, s: &TerminalSession, commands: &[TerminalCommand]) -> DomainResult<()>;
}

/// What a node says about one of its containers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContainerIdentity {
    pub name: String,
    /// The `forge.app` label, `<environment>/<service>`.
    pub app: Option<String>,
    /// The `forge.stack` label, `<environment>/<stack>`.
    pub stack: Option<String>,
}

/// Asks a node what a container is.
#[async_trait]
pub trait ContainerLookup: Send + Sync + std::fmt::Debug {
    async fn identify(&self, server: ServerId, container: &str) -> DomainResult<ContainerIdentity>;
}
