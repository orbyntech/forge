//! The deployments feed: every deploy in a workspace, newest first, and
//! their counts over time, for the console's deployments page and
//! `forge deployments list` / `stats`.
//!
//! Release rollouts are `deployments` rows. Every other deploy (a manual or
//! webhook service deploy, a stack deploy, a tag watch's redeploy) is a
//! [`DeployRun`]: the jobs one request submitted. A run's state is read from
//! its jobs, never stored ([`RunJobCounts::state`]).

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::access::Principal;
use crate::clock::Timestamp;
use crate::deploy::{DeploymentKind, DeploymentState};
use crate::error::DomainResult;
use crate::ids::{DeploymentId, EnvironmentId, JobId, ProjectId, ServiceId, StackId, WorkspaceId};
use crate::time_buckets::TimeWindow;

/// What started a deploy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploySource {
    /// A release rollout (apply, redeploy or rollback of a release).
    Release,
    /// A service deploy from the console, the CLI or the API.
    Manual,
    /// A deploy webhook, to a service or a stack.
    Webhook,
    /// A stack deploy from the console, the CLI or the API.
    Stack,
    /// A watched image tag moved.
    TagWatch,
}

impl DeploySource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Manual => "manual",
            Self::Webhook => "webhook",
            Self::Stack => "stack",
            Self::TagWatch => "tag_watch",
        }
    }

    /// Parses a stored value; `None` for an unknown value.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "release" => Self::Release,
            "manual" => Self::Manual,
            "webhook" => Self::Webhook,
            "stack" => Self::Stack,
            "tag_watch" => Self::TagWatch,
            _ => return None,
        })
    }
}

/// What a deploy run deployed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "id")]
pub enum DeployTarget {
    Service(ServiceId),
    Stack(StackId),
}

/// A deploy that is not a release rollout: the jobs one request submitted,
/// in the order it submitted them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeployRun {
    pub id: DeploymentId,
    pub workspace: WorkspaceId,
    pub target: DeployTarget,
    /// Never [`DeploySource::Release`].
    pub source: DeploySource,
    pub jobs: Vec<JobId>,
    /// Who it ran as: the caller, the webhook's owner or the watch's owner.
    pub created_by: Principal,
    pub created_at: Timestamp,
}

/// How the jobs of one deploy run stand. A job pruned since counts in none
/// of the fields.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunJobCounts {
    /// Queued or running.
    pub active: i64,
    pub failed: i64,
    pub cancelled: i64,
}

impl RunJobCounts {
    /// The run's state: running while a job is queued or running, then
    /// failed when a job failed, aborted when one was cancelled, else
    /// succeeded.
    #[must_use]
    pub const fn state(self) -> DeploymentState {
        if self.active > 0 {
            DeploymentState::Running
        } else if self.failed > 0 {
            DeploymentState::Failed
        } else if self.cancelled > 0 {
            DeploymentState::Aborted
        } else {
            DeploymentState::Succeeded
        }
    }
}

/// Stores deploy runs; the feed reads them.
#[async_trait]
pub trait DeployRunRepository: Send + Sync + std::fmt::Debug {
    /// Inserts `run` and its job list, atomically.
    async fn insert_run(&self, run: &DeployRun) -> DomainResult<()>;
}

/// Which deployments the feed reads. Every field narrows the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedFilter {
    pub workspace: WorkspaceId,
    /// Only deployments of services in this project's environments.
    pub project: Option<ProjectId>,
    /// Only deployments of services in this environment.
    pub environment: Option<EnvironmentId>,
    pub service: Option<ServiceId>,
    /// Only deployments created at or after this time.
    pub since: Option<Timestamp>,
    /// Keyset cursor: only deployments created before this time.
    pub before: Option<Timestamp>,
    /// Most rows (clamped to 1..=500 by the store).
    pub limit: u32,
}

/// One deploy in the feed, with where its service or stack lives. Its name,
/// environment and project are `None` once the service or stack is deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedEntry {
    pub id: DeploymentId,
    pub source: DeploySource,
    /// Set for a service deploy (every release rollout).
    pub service_id: Option<ServiceId>,
    pub service_name: Option<String>,
    /// Set for a stack deploy.
    pub stack_id: Option<StackId>,
    pub stack_name: Option<String>,
    pub environment_id: Option<EnvironmentId>,
    pub project_id: Option<ProjectId>,
    /// A run's state is derived from its jobs.
    pub state: DeploymentState,
    /// Release rollouts only.
    pub kind: Option<DeploymentKind>,
    /// Release rollouts only: the release rolled out.
    pub release_number: Option<i64>,
    /// Runs only: the jobs it submitted, in order.
    pub jobs: Vec<JobId>,
    pub created_by: Principal,
    pub created_at: Timestamp,
    /// A run's is its jobs' last update, once none is queued or running.
    pub finished_at: Option<Timestamp>,
}

/// How many deployments with one state fall into one bucket of time.
/// `bucket` counts steps from the start of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedStateCount {
    pub bucket: i64,
    pub state: DeploymentState,
    pub count: i64,
}

/// The deployments of one bucket of time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedBucket {
    /// Start of the bucket, epoch ms.
    pub t: i64,
    pub total: i64,
    /// Ended `failed`.
    pub failed: i64,
    /// Failed, then the previous release was put back (`rolled_back`).
    pub rolled_back: i64,
}

/// Every bucket of `window`, with the deployment counts that fall into it.
#[must_use]
pub fn fill(window: &TimeWindow, counts: &[FeedStateCount]) -> Vec<FeedBucket> {
    let mut out: Vec<FeedBucket> = window.starts().map(|t| FeedBucket { t, ..FeedBucket::default() }).collect();

    for c in counts {
        // Counts outside the window (a negative or too large bucket) are dropped.
        let Some(b) = usize::try_from(c.bucket).ok().and_then(|i| out.get_mut(i)) else { continue };

        b.total += c.count;

        match c.state {
            DeploymentState::Failed => b.failed += c.count,
            DeploymentState::RolledBack => b.rolled_back += c.count,
            _ => {}
        }
    }

    out
}

/// Reads the deployments feed.
#[async_trait]
pub trait DeploymentFeed: Send + Sync + std::fmt::Debug {
    /// Deployments and deploy runs matching `filter`, newest first.
    async fn feed(&self, filter: &FeedFilter) -> DomainResult<Vec<FeedEntry>>;
    /// Deployments matching `filter` (its `since`, `before` and `limit`
    /// ignored) created in `window`, counted per bucket and state. Buckets
    /// without deployments are left out.
    async fn feed_counts(&self, filter: &FeedFilter, window: &TimeWindow) -> DomainResult<Vec<FeedStateCount>>;
}

#[cfg(test)]
mod tests;
