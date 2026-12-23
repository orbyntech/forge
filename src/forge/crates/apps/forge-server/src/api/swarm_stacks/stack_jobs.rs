//! Deploying and removing a stack in a swarm (`swarm.stack` jobs).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::deploy_feed::DeploySource;
use forge_core::model::{Job, NewJob};
use forge_core::stacks::Stack;
use forge_core::{Action, StackId};
use forge_stacks::jobs::swarm_stack::{KIND, Payload, StackAction};
use serde_json::json;

use super::{AUDIT_STACK, principal, swarm_stack};
use crate::api::areas::{StacksArea, StacksState};
use crate::api::stacks::{note_deploy, ns_ref};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Starts a `swarm.stack` job (also used by `POST /stacks/{id}/deploy` and
/// `/down` for stacks in a Swarm cluster).
pub(in crate::api) async fn start(
    state: &StacksArea,
    caller: &Caller,
    stack: &Stack,
    action: StackAction,
) -> ApiResult<Job> {
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;
    let cluster = state.swarm_stacks.cluster_of(stack).await?;

    // Fails early (409) when the swarm has no manager yet.
    state.swarm.manager(cluster).await?;
    let mut privileged = false;
    let mut details = json!({ "stack": stack.name, "action": action.name() });

    if let StackAction::Deploy { revision } = action {
        let p = state.swarm_stacks.prepare(stack, revision, true, &principal(caller)).await?;
        p.report.ensure(true).map_err(ApiError::bad_request)?;

        if p.report.privileged {
            // Host-access settings: administrators with MFA only.
            caller.authorize(Action::StackPrivileged, ns_ref(stack.environment_id)).await?;
            privileged = true;
        }

        details["revision"] = json!(revision);
        details["rollback"] = json!(revision < stack.revision);
        details["privileged"] = json!(privileged);
    }

    let payload =
        Payload { stack_id: stack.id, cluster_id: cluster, action, privileged, stack_name: stack.name.clone() };
    let job = state
        .jobs
        .submit(NewJob {
            kind: KIND.into(),
            workspace_id: Some(stack.workspace_id),
            resource: ns_ref(stack.environment_id),
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: None,
            payload: serde_json::to_value(&payload).map_err(forge_core::DomainError::internal)?,
            max_attempts: 6,
        })
        .await?;
    details["job_id"] = json!(job.id);
    caller.audit(AUDIT_STACK, &ns_ref(stack.environment_id), Some(stack.workspace_id), details).await;

    Ok(job)
}

pub async fn stack_deploy(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(req): Json<forge_api_types::swarm::SwarmDeployInput>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let (stack, _) = swarm_stack(&state, id).await?;
    let revision = req.revision.unwrap_or(stack.revision);
    let job = start(&state, &caller, &stack, StackAction::Deploy { revision }).await?;

    // In the deployments feed like `POST /stacks/{id}/deploy` (D-286).
    note_deploy(&state, &caller, &stack, DeploySource::Stack, std::slice::from_ref(&job)).await;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn stack_remove(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let (stack, _) = swarm_stack(&state, id).await?;
    let job = start(&state, &caller, &stack, StackAction::Remove).await?;

    Ok((StatusCode::ACCEPTED, Json(job)))
}
