//! Views across many nodes, for the console's fleet pages.
//!
//! * `GET /api/v1/docker/containers?cluster=&node=`: every container of the
//!   matching nodes, asked a few nodes at a time with a deadline per node
//!   and 15 seconds for the whole answer (unanswered nodes come back with
//!   `timed_out`). Only nodes where the caller holds `server.manage` are
//!   listed. At most four listings run at once; another waits briefly,
//!   then gets `503`.
//! * `GET /api/v1/connectivity?cluster=`: the links of each node's latest
//!   connectivity probe, between nodes the caller can view.
//! * `GET /api/v1/metrics/history?cluster=&from=&to=&bucket=`: CPU and
//!   memory averaged across the nodes the caller can view, at most 500
//!   points.

use axum::Json;
use axum::extract::{Query, State};
use forge_core::model::{AgentStatus, Server};
use forge_core::{Action, ClusterId, EntityRef, ServerId};
use forge_nodes::fleet_containers::{NodeContainers, NodeTarget};
use forge_telemetry::fleet::{FleetPoint, Link};
use serde::{Deserialize, Serialize};

use crate::api::areas::TelemetryState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Default history window: the last 24 hours.
const DEFAULT_WINDOW_MS: i64 = 24 * 3_600_000;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ContainersQuery {
    /// Only the nodes of this cluster.
    #[schemars(with = "Option<String>")]
    pub cluster: Option<ClusterId>,
    /// Only this node.
    #[schemars(with = "Option<String>")]
    pub node: Option<ServerId>,
}

#[derive(Debug, Serialize)]
pub struct FleetContainers {
    pub nodes: Vec<NodeContainers>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ClusterQuery {
    /// Only the nodes of this cluster.
    #[schemars(with = "Option<String>")]
    pub cluster: Option<ClusterId>,
}

#[derive(Debug, Serialize)]
pub struct Connectivity {
    pub links: Vec<Link>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FleetHistoryQuery {
    /// Only the nodes of this cluster.
    #[schemars(with = "Option<String>")]
    pub cluster: Option<ClusterId>,
    /// Window start, epoch ms (default: 24 hours before `to`).
    pub from: Option<i64>,
    /// Window end, epoch ms (default: now).
    pub to: Option<i64>,
    /// `minute`, `hour`, `day` or seconds; widened to fit 500 points.
    pub bucket: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FleetHistory {
    pub from: i64,
    pub to: i64,
    /// The bucket width used, ms.
    pub bucket_ms: i64,
    pub points: Vec<FleetPoint>,
}

fn name(s: &Server) -> String {
    s.display_name.clone().unwrap_or_else(|| s.hostname.clone())
}

/// The enrolled, unrevoked nodes in `cluster` (all when `None`).
async fn nodes_in(state: &TelemetryState, cluster: Option<ClusterId>) -> ApiResult<Vec<Server>> {
    Ok(state
        .nodes
        .nodes()
        .await?
        .into_iter()
        .filter(|s| s.status != AgentStatus::Revoked && cluster.is_none_or(|c| s.cluster_id == Some(c)))
        .collect())
}

/// The nodes on which the caller holds `action`.
async fn allowed(caller: &Caller, action: Action, nodes: Vec<Server>) -> Vec<Server> {
    let refs = nodes.iter().map(|s| EntityRef::server(s.id)).collect();
    let can = caller.can_many(action, refs).await;

    nodes.into_iter().zip(can).filter_map(|(s, ok)| ok.then_some(s)).collect()
}

/// Every container of the matching nodes. Offline nodes are listed with
/// an error instead of being asked.
pub async fn containers(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<ContainersQuery>,
) -> ApiResult<Json<FleetContainers>> {
    let mut nodes = nodes_in(&state, q.cluster).await?;
    nodes.retain(|s| q.node.is_none_or(|n| s.id == n));
    let nodes = allowed(&caller, Action::ServerManage, nodes).await;

    let (online, offline): (Vec<Server>, Vec<Server>) =
        nodes.into_iter().partition(|s| s.status == AgentStatus::Online);
    let targets = online.iter().map(|s| NodeTarget { id: s.id, name: name(s) }).collect();
    let mut rows = state.fleet_containers.list(targets, &caller.principal().to_string()).await.map_err(|busy| {
        ApiError::new(axum::http::StatusCode::SERVICE_UNAVAILABLE, crate::error_codes::BUSY, busy.to_string())
    })?;

    rows.extend(offline.iter().map(|s| NodeContainers {
        node_id: s.id,
        node_name: name(s),
        ok: false,
        timed_out: false,
        error: Some("the node is not connected".to_owned()),
        containers: Vec::new(),
    }));

    Ok(Json(FleetContainers { nodes: rows }))
}

/// The links of each node's latest connectivity probe.
pub async fn connectivity(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<ClusterQuery>,
) -> ApiResult<Json<Connectivity>> {
    let visible = allowed(&caller, Action::View, nodes_in(&state, None).await?).await;
    let visible_ids: std::collections::HashSet<ServerId> = visible.iter().map(|s| s.id).collect();

    let latest = visible
        .iter()
        .filter(|s| q.cluster.is_none_or(|c| s.cluster_id == Some(c)))
        .filter_map(|s| state.telemetry.probes(s.id).pop().map(|run| (s.id, run)));
    let links = forge_telemetry::fleet::links(latest).into_iter().filter(|l| visible_ids.contains(&l.to)).collect();

    Ok(Json(Connectivity { links }))
}

/// CPU and memory averaged across the nodes the caller can view.
pub async fn history(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<FleetHistoryQuery>,
) -> ApiResult<Json<FleetHistory>> {
    let to = q.to.unwrap_or_else(|| state.clock.now().0);
    let from = q.from.unwrap_or(to - DEFAULT_WINDOW_MS);

    if from >= to {
        return Err(ApiError::bad_request("`from` must be before `to`"));
    }

    let bucket_ms = forge_telemetry::fleet::bucket_ms(q.bucket.as_deref(), from, to)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let nodes = allowed(&caller, Action::View, nodes_in(&state, q.cluster).await?).await;
    let points = state.fleet_metrics.history(nodes.iter().map(|s| s.id).collect(), from, to, bucket_ms).await?;

    Ok(Json(FleetHistory { from, to, bucket_ms, points }))
}
