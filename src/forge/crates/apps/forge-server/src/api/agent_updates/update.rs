//! Single and listed updates (`POST /servers/{id}/agent/update`, `POST /agents/update`).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::{AgentStatus, Job, NewJob};
use forge_core::{Action, EntityRef, ServerId};
use serde_json::{Value, json};

use super::rollout::outdated_ids;
use super::target_version;
use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_update::{SUBMIT_LOCK, active_update};
use crate::request_origin::RequestOrigin;

/// Idempotency key of a single update: one queued or running update per node
/// and target version (a double submit finds it), but a failed or cancelled
/// one does not block a retry: each ended attempt moves the key on
/// (`…`, `…:r1`, `…:r2`…). Looked up key by key, so old attempts are found
/// however many jobs ran since.
async fn update_key(state: &NodesState, id: ServerId) -> ApiResult<String> {
    use forge_core::model::JobStatus;
    let base = format!("agent.update:{id}:{}", target_version(state));

    for n in 0..MAX_UPDATE_ATTEMPTS {
        let key = if n == 0 { base.clone() } else { format!("{base}:r{n}") };
        match state.job_records.find_job_by_key(crate::jobs::agent_update::KIND, &key).await? {
            Some(j) if matches!(j.status, JobStatus::Failed | JobStatus::Cancelled) => {}
            // Free, or queued, running or succeeded: a submit with it finds that job.
            _ => return Ok(key),
        }
    }

    Err(ApiError::conflict(format!(
        "this node's update to {} failed {MAX_UPDATE_ATTEMPTS} times; fix the node before trying again",
        target_version(state)
    )))
}

/// Most attempts of one node's update to one version.
const MAX_UPDATE_ATTEMPTS: u32 = 1000;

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

async fn submit(state: &NodesState, caller: &Caller, id: ServerId) -> ApiResult<Job> {
    caller.authorize(Action::ServerCommand, EntityRef::server(id)).await?;
    let node = state.servers.get_server(id).await.map_err(|_| ApiError::not_found("node not found"))?;
    if node.status == AgentStatus::Revoked {
        return Err(ApiError::conflict("the node is revoked"));
    }

    // One update per node at a time: a rollout's update (or another key)
    // already in flight is not doubled. A double submit still finds its job.
    let _guard = SUBMIT_LOCK.lock().await;
    let key = update_key(state, id).await?;

    if let Some(other) = active_update(&*state.job_records, id).await?
        && other.idempotency_key.as_deref() != Some(key.as_str())
    {
        let why = format!("another update of this node is queued or running (job {})", other.id);
        caller
            .audit_denied(
                forge_core::audit_actions::AGENT_UPDATE,
                &EntityRef::server(id),
                Some(node.workspace_id),
                &why,
            )
            .await;

        return Err(ApiError::conflict(why));
    }

    Ok(state
        .jobs
        .submit(NewJob {
            kind: crate::jobs::agent_update::KIND.into(),
            workspace_id: Some(node.workspace_id),
            resource: EntityRef::server(id),
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: Some(key),
            payload: json!({ "server_id": id, "target": target_version(state) }),
            max_attempts: 3,
        })
        .await?)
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
    let ids: Vec<ServerId> = if req.server_ids.is_empty() { outdated_ids(&state).await? } else { req.server_ids };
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

    Ok((StatusCode::ACCEPTED, Json(json!({ "target": target_version(&state), "jobs": jobs, "refused": refused }))))
}
