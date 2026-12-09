//! Rollouts (`POST /agents/rollouts`) and the agent follow-up of a server update.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_core::{EntityKind, EntityRef};
use forge_nodes::agent_updates::RolloutOrigin;
use forge_nodes::packages::RunAs;
use serde_json::{Value, json};

use super::update::learn_download_address;
use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;

/// `POST /agents/rollouts`: updates nodes in batches, canary first; stops at
/// the first failure.
pub async fn rollout(
    State(state): State<NodesState>,
    caller: Caller,
    origin: RequestOrigin,
    Json(req): Json<forge_api_types::agent_update::RolloutRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    learn_download_address(&state, &caller, &origin).await;
    let updates = &state.agent_updates;
    let ids = if req.server_ids.is_empty() { updates.outdated_ids().await? } else { req.server_ids };
    let batches = ids.len().div_ceil(req.batch.max(1));
    let n = ids.len();
    let who = RunAs { principal: caller.principal(), context: caller.ctx() };

    let job = match updates.submit_rollout(ids, req.batch, who, RolloutOrigin::Manual).await {
        Ok(j) => j,
        Err(e) => {
            let e = ApiError::from(e);
            caller
                .audit_denied(forge_core::audit_actions::AGENT_ROLLOUT, &EntityRef::platform(), None, &e.message)
                .await;

            return Err(e);
        }
    };

    caller
        .audit(
            forge_core::audit_actions::AGENT_ROLLOUT,
            &EntityRef::new(EntityKind::Job, job.id),
            job.workspace_id,
            json!({ "nodes": n, "batch": req.batch, "batches": batches, "target": updates.target() }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(json!({ "job": job, "target": updates.target(), "nodes": n, "batches": batches }))))
}

/// The agent follow-up of a server update (D-098), when the update asked
/// for a rollout: [`forge_nodes::agent_updates::AgentUpdates::follow_up`].
pub(crate) async fn update_follow_up(state: NodesState, f: crate::update::AgentFollowUp) {
    if f.mode != "rollout" {
        return;
    }

    let who = RunAs { principal: f.principal, context: f.context };
    state.agent_updates.follow_up(who, f.batch).await;
}
