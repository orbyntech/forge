//! What happens in Forge, in words: the events of the console's Live events
//! panel (D-324). Types and the storage port; no I/O.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::model::{AgentStatus, JobStatus};
use crate::notifications::AlarmTransition;
use crate::{DomainResult, EntityRef, JobId, ServerId, Timestamp};

/// Most events in one page of history.
pub const MAX_PAGE: u32 = 500;

/// What an event is about; the console shows an icon and a filter for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityCategory {
    Deploy,
    Service,
    Site,
    Package,
    Container,
    Health,
    Alert,
    Certificate,
    Config,
    Release,
    Update,
    Node,
    Network,
    Other,
}

/// How much attention an event needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivitySeverity {
    Info,
    Ok,
    Warning,
    Failure,
}

/// Something an event names and links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedRef {
    pub id: String,
    pub name: String,
}

impl NamedRef {
    #[must_use]
    pub fn new(id: impl ToString, name: impl Into<String>) -> Self {
        Self { id: id.to_string(), name: name.into() }
    }
}

/// A job's part of an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobActivity {
    pub job_id: JobId,
    /// The job kind, for clients that refresh what the job changes.
    pub kind: String,
    pub status: JobStatus,
    /// The step as the job names it.
    pub step: Option<String>,
    /// The step in words.
    pub step_label: Option<String>,
    pub created_at: Timestamp,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    /// Why it failed: one short line, never the job's output.
    pub error: Option<String>,
}

/// What produced an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActivitySource {
    Job(JobActivity),
    Server {
        server_id: ServerId,
        status: AgentStatus,
    },
    /// Anything else.
    Activity {
        /// How often it happened, for events that are counted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
    },
}

/// One event. A later event with the same `id` replaces the earlier one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub id: String,
    /// Server time of this change.
    pub at: Timestamp,
    pub category: ActivityCategory,
    pub severity: ActivitySeverity,
    pub title: String,
    pub detail: Option<String>,
    /// A routine check nobody asked for.
    pub background: bool,
    pub service: Option<NamedRef>,
    pub stack: Option<NamedRef>,
    pub node: Option<NamedRef>,
    pub environment: Option<NamedRef>,
    /// Who caused it; `None`: Forge itself.
    pub actor: Option<String>,
    #[serde(flatten)]
    pub source: ActivitySource,
    /// A reader must be able to view every one of these. Never sent.
    #[serde(skip)]
    pub visible_to: Vec<EntityRef>,
}

impl Activity {
    /// The job of this event, while it has not ended.
    #[must_use]
    pub fn unfinished_job(&self) -> Option<JobId> {
        match &self.source {
            ActivitySource::Job(j) if !j.status.is_terminal() => Some(j.job_id),
            _ => None,
        }
    }
}

/// Stores events for the panel's history.
#[async_trait]
pub trait ActivityRepository: Send + Sync + std::fmt::Debug {
    /// Stores the event, replacing the one with its id.
    async fn put_activity(&self, a: &Activity) -> DomainResult<()>;
    /// Stores the event unless its id is stored already. Returns whether it is new.
    async fn add_activity(&self, a: &Activity) -> DomainResult<bool>;
    async fn get_activity(&self, id: &str) -> DomainResult<Option<Activity>>;
    /// Events before `before`, newest first, at most `limit` (clamped to
    /// [`MAX_PAGE`]); background ones only when `background`.
    async fn recent_activity(
        &self,
        before: Option<Timestamp>,
        background: bool,
        limit: u32,
    ) -> DomainResult<Vec<Activity>>;
    /// Jobs whose event says that they have not ended, at most `limit`.
    async fn unfinished_activity(&self, limit: u32) -> DomainResult<Vec<JobId>>;
    /// Deletes events older than `before`, and background ones older than
    /// `background_before`. Returns rows removed.
    async fn sweep_activity(&self, before: Timestamp, background_before: Timestamp) -> DomainResult<u64>;
    /// Alarms that fired, resolved or ended after `after`, oldest first.
    async fn alarm_changes(&self, after: Timestamp, limit: u32) -> DomainResult<Vec<AlarmTransition>>;
}
