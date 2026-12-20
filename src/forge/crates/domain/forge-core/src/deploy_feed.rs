//! The deployments feed: the deployments of every service in a workspace,
//! newest first, and their counts over time, for the console's deployments
//! page and `forge deploy list` / `stats`.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::access::Principal;
use crate::clock::Timestamp;
use crate::deploy::{DeploymentKind, DeploymentState};
use crate::error::DomainResult;
use crate::ids::{DeploymentId, EnvironmentId, ProjectId, ServiceId, WorkspaceId};
use crate::time_buckets::TimeWindow;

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

/// One deployment in the feed, with where its service lives. The service's
/// name, environment and project are `None` once the service is deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedEntry {
    pub id: DeploymentId,
    pub service_id: ServiceId,
    pub service_name: Option<String>,
    pub environment_id: Option<EnvironmentId>,
    pub project_id: Option<ProjectId>,
    pub state: DeploymentState,
    pub kind: DeploymentKind,
    pub release_number: i64,
    pub created_by: Principal,
    pub created_at: Timestamp,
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
    /// Deployments matching `filter`, newest first.
    async fn feed(&self, filter: &FeedFilter) -> DomainResult<Vec<FeedEntry>>;
    /// Deployments matching `filter` (its `since`, `before` and `limit`
    /// ignored) created in `window`, counted per bucket and state. Buckets
    /// without deployments are left out.
    async fn feed_counts(&self, filter: &FeedFilter, window: &TimeWindow) -> DomainResult<Vec<FeedStateCount>>;
}

#[cfg(test)]
mod tests;
