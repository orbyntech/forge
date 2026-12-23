//! The deployments feed of a workspace, for the console's deployments page
//! and `forge deploy list` / `stats`.
//!
//! * `GET /api/v1/deployments?project=&environment=&service=&since=&before=&limit=`:
//!   newest first, 1 to 200 rows (default 50): release rollouts and every
//!   other deploy (manual, webhook, stack, tag watch). Each row is checked
//!   with `view` on its service, or on a stack's environment (on the
//!   workspace once the service or stack is deleted), in one batch per page.
//! * `GET /api/v1/deployments/stats?since=&bucket=hour|day&project=&environment=`:
//!   deployments, failures and rollbacks per bucket (at most 200 buckets).
//!   Counts cover a whole scope, so they need `view` on the environment, else
//!   the project, else the workspace.

use axum::Json;
use axum::extract::{Query, State};
use forge_api_types::deployment::{DeploymentBucket, DeploymentRow};
use forge_core::deploy_feed::{FeedEntry, FeedFilter, fill};
use forge_core::time_buckets::{BucketWidth, TimeWindow};
use forge_core::{Action, EntityKind, EntityRef, EnvironmentId, ProjectId, ServiceId, Timestamp, WorkspaceId};
use serde::Deserialize;

use crate::api::areas::WorkloadsState;
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;

/// Default and largest page of the feed.
const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

/// Store pages read at most for one answer while rows are filtered out.
const MAX_PAGES: usize = 20;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FeedQuery {
    /// The workspace (default: this deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Only services in this project's environments.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub project: Option<ProjectId>,
    /// Only services in this environment.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment: Option<EnvironmentId>,
    /// Only this service.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub service: Option<ServiceId>,
    /// Only deployments created at or after this time (epoch ms).
    #[serde(default)]
    pub since: Option<i64>,
    /// Cursor: only deployments created before this time (epoch ms),
    /// normally the `created_at` of the last row of the previous page.
    #[serde(default)]
    pub before: Option<i64>,
    /// Rows, 1 to 200 (default 50).
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StatsQuery {
    /// The workspace (default: this deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Start of the window, epoch ms (default: 48 hours back for `hour`, 30
    /// days for `day`; at most 200 buckets are counted).
    #[serde(default)]
    pub since: Option<i64>,
    /// `hour` or `day` (default `day`), in UTC.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub bucket: Option<BucketWidth>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub project: Option<ProjectId>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment: Option<EnvironmentId>,
}

/// What `view` is checked on for a row: its service, its stack's
/// environment (stacks are guarded there), or the workspace once the
/// service or stack is gone.
fn row_target(e: &FeedEntry, ws: WorkspaceId) -> EntityRef {
    match (e.service_id, e.service_name.is_some(), e.stack_name.is_some(), e.environment_id) {
        (Some(id), true, _, _) => EntityRef::new(EntityKind::Service, id),
        (None, _, true, Some(env)) => EntityRef::new(EntityKind::Environment, env),
        _ => EntityRef::workspace(ws),
    }
}

fn row(e: FeedEntry) -> DeploymentRow {
    DeploymentRow {
        id: e.id,
        source: e.source,
        service_id: e.service_id,
        service_name: e.service_name,
        stack_id: e.stack_id,
        stack_name: e.stack_name,
        environment_id: e.environment_id,
        project_id: e.project_id,
        status: e.state,
        kind: e.kind,
        release: e.release_number,
        jobs: e.jobs,
        principal: e.created_by.to_string(),
        created_at: e.created_at,
        finished_at: e.finished_at,
    }
}

/// `GET /api/v1/deployments`: the workspace's deployments, newest first.
pub async fn list(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<FeedQuery>,
) -> ApiResult<Json<Vec<forge_api_types::deployment::DeploymentRow>>> {
    let ws = q.workspace.unwrap_or(default);
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut filter = FeedFilter {
        workspace: ws,
        project: q.project,
        environment: q.environment,
        service: q.service,
        since: q.since.map(Timestamp),
        before: q.before.map(Timestamp),
        limit,
    };

    // The view check runs after the query, so page on until the list is
    // full or the rows run out; bounded by MAX_PAGES.
    let mut out: Vec<DeploymentRow> = Vec::new();

    for _ in 0..MAX_PAGES {
        let page = state.deploy_feed.feed(&filter).await?;
        let full = page.len() == limit as usize;
        filter.before = page.last().map(|e| e.created_at);
        let allowed = caller.can_many(Action::View, page.iter().map(|e| row_target(e, ws)).collect()).await;
        out.extend(page.into_iter().zip(allowed).filter(|(_, ok)| *ok).map(|(e, _)| row(e)));

        if out.len() >= limit as usize || !full {
            break;
        }
    }

    out.truncate(limit as usize);

    Ok(Json(out))
}

/// `GET /api/v1/deployments/stats`: deployment counts per hour or day.
pub async fn stats(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<StatsQuery>,
) -> ApiResult<Json<forge_api_types::deployment::DeploymentStats>> {
    let ws = q.workspace.unwrap_or(default);

    let scope = match (q.environment, q.project) {
        (Some(env), _) => EntityRef::new(EntityKind::Environment, env),
        (None, Some(project)) => EntityRef::new(EntityKind::Project, project),
        (None, None) => EntityRef::workspace(ws),
    };

    caller.authorize(Action::View, scope).await?;

    let window = TimeWindow::new(q.since.map(Timestamp), state.clock.now(), q.bucket.unwrap_or(BucketWidth::Day));
    let filter = FeedFilter {
        workspace: ws,
        project: q.project,
        environment: q.environment,
        service: None,
        since: None,
        before: None,
        limit: MAX_LIMIT,
    };
    let counts = state.deploy_feed.feed_counts(&filter, &window).await?;
    let buckets = fill(&window, &counts)
        .into_iter()
        .map(|b| DeploymentBucket { t: b.t, total: b.total, failed: b.failed, rolled_back: b.rolled_back })
        .collect();

    Ok(Json(forge_api_types::deployment::DeploymentStats { buckets }))
}
