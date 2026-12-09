//! Rollouts (`POST /agents/rollouts`) and the agent follow-up of a server update.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_core::model::{Job, NewJob};
use forge_core::{Action, EntityKind, EntityRef, ServerId};
use serde_json::{Value, json};

use super::target_version;
use super::update::learn_download_address;
use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_update::{SUBMIT_LOCK, active_jobs};
use crate::request_origin::RequestOrigin;

/// The nodes "every outdated node" covers: outdated, online, and able to
/// update themselves (or not saying; see [`crate::agent_update_policy`]).
pub(super) async fn outdated_ids(state: &NodesState) -> ApiResult<Vec<ServerId>> {
    Ok(state.agent_updates.eligible_ids().await?)
}

/// Submits an `agent.rollout` job as `principal` with `ctx` (shared by the
/// API and the auto-update task). Every node is checked for `server.command`
/// up front, so a rollout never stops halfway on a permission it lacked; on
/// the automatic path each refused node is audited. Only one rollout is
/// queued or running at a time: a waiting rollout holds a worker slot, so
/// several could stall the job engine.
pub(super) async fn submit_rollout(
    state: &NodesState,
    ids: Vec<ServerId>,
    batch: usize,
    principal: forge_core::Principal,
    ctx: forge_core::AuthzContext,
    origin: &str,
) -> ApiResult<Job> {
    if ids.is_empty() {
        return Err(ApiError::conflict("no outdated online Linux node to update"));
    }

    if ids.len() > 500 {
        return Err(ApiError::bad_request("at most 500 nodes per rollout"));
    }

    if batch == 0 || batch > crate::jobs::agent_rollout::MAX_BATCH {
        return Err(ApiError::bad_request("batch: 1 to 100 nodes"));
    }

    if state.config.jobs.concurrency < 2 {
        return Err(ApiError::conflict("rollouts need [jobs] concurrency of at least 2"));
    }

    let mut refused: Option<(forge_core::DomainError, Vec<ServerId>)> = None;

    for id in &ids {
        let req = forge_core::AccessRequest::new(principal.clone(), Action::ServerCommand, EntityRef::server(*id), ctx);
        if let Err(e) = state.authz.authorize(&req).await {
            refused.get_or_insert_with(|| (e, Vec::new())).1.push(*id);
        }
    }

    if let Some((e, nodes)) = refused {
        if origin == "auto" {
            for id in &nodes {
                state
                    .audit_system_outcome(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_NODE_REFUSED,
                        forge_core::model::AuditOutcome::Denied,
                        json!({ "as": principal.to_string(), "server_id": id, "target": target_version(state) }),
                    )
                    .await;
            }
        }

        let mut err = ApiError::from(e);
        err.message = format!("{} ({} of {} nodes refused)", err.message, nodes.len(), ids.len());

        return Err(err);
    }

    // Each child job is filed under its node's own workspace.
    let workspaces: serde_json::Map<String, Value> = state
        .servers
        .list_servers(None)
        .await?
        .into_iter()
        .filter(|s| ids.contains(&s.id))
        .map(|s| (s.id.to_string(), json!(s.workspace_id)))
        .collect();
    let _guard = SUBMIT_LOCK.lock().await;

    if let Some(j) = active_jobs(&*state.job_records, crate::jobs::agent_rollout::KIND).await?.first() {
        return Err(ApiError::conflict(format!(
            "rollout {} is still queued or running: wait for it to finish or cancel it",
            j.id
        )));
    }

    // On the platform, not a workspace: the rollout lists nodes (and their
    // errors) from every workspace, so only platform-wide roles see or
    // cancel it.
    Ok(state
        .jobs
        .submit(NewJob {
            kind: crate::jobs::agent_rollout::KIND.into(),
            workspace_id: None,
            resource: EntityRef::platform(),
            principal,
            context: ctx,
            idempotency_key: None,
            payload: json!({
                "server_ids": ids, "workspaces": workspaces, "batch": batch, "origin": origin,
                "target": target_version(state),
            }),
            max_attempts: 1,
        })
        .await?)
}

/// `POST /agents/rollouts`: updates nodes in batches, canary first; stops at
/// the first failure.
pub async fn rollout(
    State(state): State<NodesState>,
    caller: Caller,
    origin: RequestOrigin,
    Json(req): Json<forge_api_types::agent_update::RolloutRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    learn_download_address(&state, &caller, &origin).await;
    let ids = if req.server_ids.is_empty() { outdated_ids(&state).await? } else { req.server_ids };
    let batches = ids.len().div_ceil(req.batch.max(1));
    let n = ids.len();

    let job = match submit_rollout(&state, ids, req.batch, caller.principal(), caller.ctx(), "manual").await {
        Ok(j) => j,
        Err(e) => {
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
            json!({ "nodes": n, "batch": req.batch, "batches": batches, "target": target_version(&state) }),
        )
        .await;

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "job": job, "target": target_version(&state), "nodes": n, "batches": batches })),
    ))
}

// ------------------------------------------------- after a server update

/// How long the follow-up waits for agents to reconnect after the restart.
const FOLLOW_UP_WAIT: std::time::Duration = std::time::Duration::from_secs(180);
const FOLLOW_UP_POLL: std::time::Duration = std::time::Duration::from_secs(15);

/// The agent follow-up of a server update (D-098): once the new server
/// serves and the agents have reconnected, one canary rollout of every
/// outdated online Linux agent to this version, as the person who applied
/// the update (every node re-authorized as `server.command`). Audited as
/// `system.update.agents` with the outcome.
pub(crate) async fn update_follow_up(state: NodesState, f: crate::update::AgentFollowUp) {
    use forge_core::model::AuditOutcome;

    if f.mode != "rollout" {
        return;
    }

    let who = f.principal.to_string();

    // Wait until the reconnecting fleet settles: the same outdated set on two
    // polls in a row, or the deadline.
    let deadline = tokio::time::Instant::now() + FOLLOW_UP_WAIT;
    let mut last: Option<Vec<ServerId>> = None;

    let ids = loop {
        tokio::time::sleep(FOLLOW_UP_POLL).await;

        let now = match outdated_ids(&state).await {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!(error = %e.message, "agent follow-up: listing nodes failed");
                Vec::new()
            }
        };

        if (!now.is_empty() && last.as_ref() == Some(&now)) || tokio::time::Instant::now() >= deadline {
            break now;
        }

        last = Some(now);
    };

    if ids.is_empty() {
        state
            .audit_system(
                forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                json!({ "as": who, "target": target_version(&state), "nodes": 0, "result": "nothing to update" }),
            )
            .await;
        return;
    }

    let n = ids.len();

    match submit_rollout(&state, ids, f.batch, f.principal, f.context, "update").await {
        Ok(job) => {
            state
                .audit_system(
                    forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                    json!({ "as": who, "job": job.id, "nodes": n, "batch": f.batch, "target": target_version(&state) }),
                )
                .await;
        }
        Err(e) => {
            let outcome = if matches!(e.status, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED) {
                AuditOutcome::Denied
            } else {
                AuditOutcome::Failure
            };

            tracing::warn!(error = %e.message, "agent follow-up of the update was not started");
            state
                .audit_system_outcome(
                    forge_core::audit_actions::SYSTEM_UPDATE_AGENTS,
                    outcome,
                    json!({ "as": who, "target": target_version(&state), "nodes": n, "error": e.message }),
                )
                .await;
        }
    }
}
