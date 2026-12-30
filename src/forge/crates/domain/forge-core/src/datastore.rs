//! The main data store (D-358): what the database behind Forge holds, how
//! much room it takes, and which history an administrator may clear.
//!
//! Only finished history can be cleared. The audit log, the terminal
//! command log, and everything that describes the fleet have no
//! [`StoreHistory`], so no caller can ask for them.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{DomainResult, Timestamp};

/// The database engine behind Forge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreEngine {
    Sqlite,
    Postgres,
}

/// What a group of tables is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreArea {
    /// Accounts, nodes, services, sites, secrets and settings.
    Configuration,
    Jobs,
    Deployments,
    Alarms,
    Notifications,
    Activity,
    HealthHistory,
    /// The commands typed in terminals.
    CommandLog,
    AuditLog,
}

impl StoreArea {
    /// The area `table` belongs to. A table nobody named here counts as
    /// configuration, which cannot be cleared.
    #[must_use]
    pub fn of_table(table: &str) -> Self {
        match table {
            "jobs" | "job_steps" | "deploy_runs" | "deploy_run_jobs" => Self::Jobs,
            "deployments" | "deployment_events" => Self::Deployments,
            "alarms" | "alarm_events" | "alarm_transitions" => Self::Alarms,
            "notification_deliveries" | "notification_attempts" => Self::Notifications,
            "activity" => Self::Activity,
            "observation_history" | "observation_transitions" => Self::HealthHistory,
            "terminal_sessions" | "terminal_commands" | "terminal_recordings" => Self::CommandLog,
            "audit_log" => Self::AuditLog,
            _ => Self::Configuration,
        }
    }

    /// The history of this area that may be cleared.
    #[must_use]
    pub const fn history(self) -> Option<StoreHistory> {
        match self {
            Self::Jobs => Some(StoreHistory::Jobs),
            Self::Deployments => Some(StoreHistory::Deployments),
            Self::Alarms => Some(StoreHistory::Alarms),
            Self::Notifications => Some(StoreHistory::Notifications),
            Self::Activity => Some(StoreHistory::Activity),
            Self::HealthHistory => Some(StoreHistory::HealthHistory),
            Self::Configuration | Self::CommandLog | Self::AuditLog => None,
        }
    }
}

/// History that may be cleared, each with what always stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreHistory {
    /// Finished jobs and their steps. A job that something still refers to
    /// stays: the last job of a service, stack or package, the job of a kept
    /// deployment, and the one that approved a privileged service.
    Jobs,
    /// Finished deployments and their events, except the newest
    /// [`DEPLOYMENTS_KEPT`] and the last successful one of each service.
    Deployments,
    /// Alarms that are over, except those with a message still to send.
    Alarms,
    /// Messages that were sent, failed or cancelled.
    Notifications,
    /// Live events.
    Activity,
    /// Past health values. The current ones stay.
    HealthHistory,
}

impl StoreHistory {
    /// The smallest age, in days, that may be cleared. Jobs, deployments,
    /// alarms and messages of the last week may still be worked on.
    #[must_use]
    pub const fn min_days(self) -> u32 {
        match self {
            Self::Jobs | Self::Deployments | Self::Alarms | Self::Notifications => 7,
            Self::Activity | Self::HealthHistory => 1,
        }
    }
}

/// Settings under this prefix record who approved a privileged service on a
/// node, and with which job. That job counts as referred to.
pub const PRIVILEGED_APPROVAL_PREFIX: &str = "service.privileged_approval.";

/// Finished deployments of each service that are never cleared.
pub const DEPLOYMENTS_KEPT: u32 = 10;

/// One table and the room it takes, its indexes included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreTable {
    pub name: String,
    pub rows: u64,
    pub bytes: u64,
}

/// The state of the database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreFacts {
    pub engine: StoreEngine,
    /// The version of the engine.
    pub version: String,
    /// The size of the database, without its write-ahead log.
    pub size_bytes: u64,
    /// Room inside the file that new data fills first. SQLite only.
    pub free_bytes: Option<u64>,
    /// The size of the write-ahead log. SQLite only.
    pub wal_bytes: Option<u64>,
    /// Whether the row counts are the engine's estimates (PostgreSQL).
    pub rows_estimated: bool,
    pub tables: Vec<StoreTable>,
}

/// What the database can tell about itself, and its housekeeping.
#[async_trait]
pub trait DataStore: Send + Sync + std::fmt::Debug {
    /// Reads every page of a SQLite file, so callers keep the answer a while.
    async fn facts(&self) -> DomainResult<StoreFacts>;

    /// How many entries of `what` from before `before` may be cleared.
    async fn count_history(&self, what: StoreHistory, before: Timestamp) -> DomainResult<u64>;

    /// Deletes up to `limit` such entries with everything that belongs to
    /// them, in one transaction. Returns how many went.
    async fn clear_history(&self, what: StoreHistory, before: Timestamp, limit: u32) -> DomainResult<u64>;

    /// Rewrites the file without its free room, which gives that room back to
    /// the disk. Nothing else can write meanwhile. An error on PostgreSQL,
    /// which reuses its room by itself.
    async fn compact(&self) -> DomainResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_and_configuration_have_no_history_to_clear() {
        for t in ["audit_log", "terminal_commands", "terminal_sessions", "users", "secrets", "a_new_table"] {
            assert_eq!(StoreArea::of_table(t).history(), None, "{t}");
        }

        assert_eq!(StoreArea::of_table("job_steps").history(), Some(StoreHistory::Jobs));
    }
}
