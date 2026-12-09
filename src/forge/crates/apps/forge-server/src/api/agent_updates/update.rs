//! Single and listed updates (`POST /servers/{id}/agent/update`, `POST /agents/update`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::Job;
use forge_core::{Action, EntityRef, ServerId};
use forge_nodes::packages::RunAs;
use serde_json::{Value, json};

use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;

/// Before an update is queued, learns the address the administrator is on
/// as the one nodes download from (D-167), the way signing in does. Without
/// it, a console session that started before the address was ever recorded
/// (kept across a server upgrade, for example) queues updates that fail at
/// `send` with "Forge does not know an address nodes can download from yet".
/// The same checks as at sign-in apply ([`crate::public_address::record_admin_address`]:
/// `system.update` on the platform and a host this machine or its
/// configuration vouches for). Only for people in the console or the CLI: not
/// for API keys or approved connector requests. Nothing to do when the
/// address is pinned or `node_public_url` is set.
pub(super) async fn learn_download_address(state: &NodesState, caller: &Caller, origin: &RequestOrigin) {
    if state.config.node_public_url.is_some() || state.public_address.pinned().is_some() {
        return;
    }

    if caller.via_api_key() || caller.approved_replay() {
        return;
    }

    let forge_core::Principal::User(user) = caller.principal();
    let sources = crate::public_address::AdminAddressSources::from_platform(state);
    crate::public_address::record_admin_address(&sources, state.authz.as_ref(), &state.audit, user, origin).await;
}

/// Queues node `id`'s update after authorizing `server.command` on it; a
/// node with another update in flight is refused and audited.
async fn submit(state: &NodesState, caller: &Caller, id: ServerId) -> ApiResult<Job> {
    caller.authorize(Action::ServerCommand, EntityRef::server(id)).await?;
    let who = RunAs { principal: caller.principal(), context: caller.ctx() };

    match state.agent_updates.submit_update(id, who).await {
        Ok(job) => Ok(job),
        Err(refused) => {
            let e = ApiError::from(refused.error);

            if let Some(ws) = refused.audit_in {
                caller
                    .audit_denied(forge_core::audit_actions::AGENT_UPDATE, &EntityRef::server(id), Some(ws), &e.message)
                    .await;
            }

            Err(e)
        }
    }
}

/// Updates one node's agent.
pub async fn update_one(
    State(state): State<NodesState>,
    caller: Caller,
    origin: RequestOrigin,
    Path(id): Path<ServerId>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    learn_download_address(&state, &caller, &origin).await;
    Ok((StatusCode::ACCEPTED, Json(submit(&state, &caller, id).await?)))
}

/// Updates the listed nodes, or every outdated online Linux node.
pub async fn update_many(
    State(state): State<NodesState>,
    caller: Caller,
    origin: RequestOrigin,
    Json(req): Json<forge_api_types::agent_update::UpdateMany>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    learn_download_address(&state, &caller, &origin).await;

    // Listed nodes are always submitted, so a node's own refusal is recorded;
    // only "every outdated node" leaves out those that cannot take it.
    let ids: Vec<ServerId> =
        if req.server_ids.is_empty() { state.agent_updates.outdated_ids().await? } else { req.server_ids };

    if ids.len() > 500 {
        return Err(ApiError::bad_request("at most 500 nodes per request"));
    }

    let mut jobs = Vec::new();
    let mut refused = Vec::new();

    for id in ids {
        match submit(&state, &caller, id).await {
            Ok(j) => jobs.push(json!({ "server_id": id, "job_id": j.id })),
            Err(e) => refused.push(json!({ "server_id": id, "error": e.message })),
        }
    }

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "target": state.agent_updates.target(), "jobs": jobs, "refused": refused })),
    ))
}
