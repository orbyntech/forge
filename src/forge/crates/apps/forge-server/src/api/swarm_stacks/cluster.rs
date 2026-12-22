//! Reads and network setup across a Swarm cluster: its stacks, networks,
//! advertise addresses and task stats.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_catalog::swarm::SwarmNetwork;
use forge_core::{Action, ClusterId, EntityRef, ServerId, StackId};
use forge_nodes::node_addresses::AddressChoice;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{AUDIT_NETWORK_SHARED, principal};
use crate::api::areas::StacksState;
use crate::api::stacks::ns_ref;
use crate::auth::Caller;
use crate::error::ApiResult;

/// A stack in one of the cluster's environments.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ClusterStack {
    #[schemars(with = "String")]
    pub id: StackId,
    pub name: String,
    #[schemars(with = "String")]
    pub environment_id: forge_core::EnvironmentId,
    pub environment: String,
    pub revision: i64,
    /// 0: not deployed to the swarm.
    pub deployed_revision: i64,
}

/// Stacks of the cluster's environments; only environments the caller can view.
pub async fn stacks(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Vec<ClusterStack>>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    let mut out = Vec::new();

    for (e, s) in state.swarm_stacks.cluster_stacks(id).await? {
        if !caller.can(Action::View, ns_ref(e.id)).await {
            continue;
        }

        out.push(ClusterStack {
            id: s.id,
            name: s.name,
            environment_id: e.id,
            environment: e.name,
            revision: s.revision,
            deployed_revision: s.deployed_revision,
        });
    }

    Ok(Json(out))
}

pub async fn networks(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Vec<SwarmNetwork>>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    state.swarm.swarm_cluster(id).await?;

    Ok(Json(state.swarm_stacks.networks(id, &principal(&caller)).await?))
}

pub async fn ensure_shared(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::SwarmManage, EntityRef::cluster(id)).await?;
    state.swarm.swarm_cluster(id).await?;

    if let Err(e) = state.swarm_stacks.ensure_shared(id, &principal(&caller)).await {
        caller.audit_failed(AUDIT_NETWORK_SHARED, &EntityRef::cluster(id), None, json!({}), &e.to_string()).await;
        return Err(e.into());
    }

    caller.audit(AUDIT_NETWORK_SHARED, &EntityRef::cluster(id), None, json!({})).await;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddressQuery {
    #[schemars(with = "String")]
    pub server_id: ServerId,
}

/// Addresses the node could advertise to the swarm, the mesh address first.
pub async fn addresses(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Query(q): Query<AddressQuery>,
) -> ApiResult<Json<Vec<AddressChoice>>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;

    Ok(Json(state.swarm_stacks.addresses(id, q.server_id).await?))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StatsQuery {
    /// Docker node ids, comma-separated (the nodes the viewed tasks run on).
    pub nodes: String,
}

/// CPU and memory of the Swarm tasks on these nodes, sampled live (reused
/// for ten seconds per node).
pub async fn task_stats(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Query(q): Query<StatsQuery>,
) -> ApiResult<Json<Vec<forge_catalog::swarm::TaskStat>>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    state.swarm.swarm_cluster(id).await?;
    let nodes: Vec<String> = q
        .nodes
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .take(forge_stacks::swarm_stacks::MAX_STATS_NODES)
        .map(str::to_owned)
        .collect();

    Ok(Json(state.swarm_stacks.task_stats(id, &nodes, &principal(&caller)).await?))
}
