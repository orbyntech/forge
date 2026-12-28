//! What a service needs and its nodes lack (D-331): a warning when the
//! service is placed, a refusal when it is deployed.

use axum::Json;
use axum::extract::{Path, State};
use forge_core::model::Service;
use forge_core::{Action, EntityRef, ServerId, ServiceId};
use forge_nodes::node_fit::{Gap, Needs};
use serde::Serialize;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::app::build_spec;

use super::*;

/// Most nodes one request may ask about.
const MAX_NODES: usize = 100;

/// One thing a node lacks.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct NodeGap {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(flatten)]
    #[schemars(with = "serde_json::Value")]
    pub gap: Gap,
    /// What to do about it.
    pub message: String,
}

/// What `app` needs and each of `nodes` lacks. A node that does not answer
/// lacks nothing, so its own deploy reports the problem.
pub(crate) async fn node_gaps(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    nodes: &[ServerId],
) -> ApiResult<Vec<NodeGap>> {
    let needs = Needs::of(&build_spec(app, None).map_err(ApiError::bad_request)?);
    let mut out = Vec::new();

    if needs.is_empty() {
        return Ok(out);
    }

    let principal = caller.principal().to_string();
    let answers = futures::future::join_all(nodes.iter().map(|n| state.node_fit.gaps(*n, &principal, &needs))).await;

    for (server_id, gaps) in nodes.iter().copied().zip(answers) {
        let gaps = gaps?;

        if gaps.is_empty() {
            continue;
        }

        let name = state.node_fit.name(server_id).await?;
        out.extend(gaps.into_iter().map(|gap| NodeGap { server_id, message: gap.message(&name), gap }));
    }

    Ok(out)
}

/// Refuses a deploy of `app` while one of `nodes` lacks something, before
/// anything changes on the others.
pub(crate) async fn require_fit(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    nodes: &[ServerId],
) -> ApiResult<()> {
    let gaps = node_gaps(state, caller, app, nodes).await?;

    if gaps.is_empty() {
        return Ok(());
    }

    let lines: Vec<String> = gaps.into_iter().map(|g| g.message).collect();

    Err(ApiError::new(axum::http::StatusCode::CONFLICT, crate::error_codes::NODE_LACKS, lines.join("; ")))
}

/// `POST /services/{id}/node-check`: what the service needs and these nodes
/// lack. Changes nothing.
pub async fn node_check(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<forge_api_types::service::NodeCheckInput>,
) -> ApiResult<Json<Vec<NodeGap>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, ns_ref(app.environment_id)).await?;

    if input.server_ids.len() > MAX_NODES {
        return Err(ApiError::bad_request(format!("ask about at most {MAX_NODES} nodes at a time")));
    }

    for server in &input.server_ids {
        caller.authorize(Action::ServerManage, EntityRef::server(*server)).await?;
    }

    Ok(Json(node_gaps(&state, &caller, &app, &input.server_ids).await?))
}
