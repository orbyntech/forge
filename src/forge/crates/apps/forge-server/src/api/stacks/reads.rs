//! Listing stacks, reading one and its revisions.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::stacks::StackRevision;
use forge_core::{Action, EnvironmentId, ServerId, StackId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::StacksState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_stacks::stacks::{open_env, plan, preview};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    #[schemars(with = "Option<String>")]
    pub server_id: Option<ServerId>,
}

/// Stacks with their node parts. Only environments the caller can view.
pub async fn list(
    State(state): State<StacksState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<Value>>> {
    let stacks = state.stacks.list_stacks(q.environment_id).await?;
    let mut out = Vec::new();

    for s in stacks {
        if !caller.can(Action::View, ns_ref(s.environment_id)).await {
            continue;
        }

        let nodes = state.stacks.list_nodes(s.id).await?;

        if let Some(server) = q.server_id
            && !nodes.iter().any(|n| n.server_id == server)
            && s.default_server != server
        {
            continue;
        }

        out.push(json!({ "stack": s, "nodes": nodes }));
    }

    Ok(Json(out))
}

pub async fn get(State(state): State<StacksState>, caller: Caller, Path(id): Path<StackId>) -> ApiResult<Json<Value>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;
    let rev =
        state.stacks.get_revision(id, stack.revision).await?.ok_or_else(|| ApiError::not_found("revision missing"))?;
    let ns = ns_name(&state, stack.environment_id).await?;
    let env = open_env(&state.envelope, id, stack.env_sealed.as_deref()).map_err(internal_with_detail)?;

    // A stack whose nodes or placement changed still opens; the preview says why.
    let p = plan(
        &deps(&state),
        stack.workspace_id,
        stack.default_server,
        &ns,
        &stack.name,
        stack.dir.as_deref(),
        &rev.content,
        &env,
        true,
    )
    .await
    .map_or_else(|e| json!({ "error": e }), |p| preview(&p));
    let nodes = state.stacks.list_nodes(id).await?;

    Ok(Json(json!({
        "stack": stack,
        "content": rev.content,
        "dir": forge_stacks::stacks::stack_dir(stack.dir.as_deref(), &ns, &stack.name),
        "nodes": nodes,
        "preview": p,
    })))
}

pub async fn revisions(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<Json<Vec<StackRevision>>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;

    Ok(Json(state.stacks.list_revisions(id).await?))
}

pub async fn revision(
    State(state): State<StacksState>,
    caller: Caller,
    Path((id, n)): Path<(StackId, i64)>,
) -> ApiResult<Json<StackRevision>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;

    Ok(Json(state.stacks.get_revision(id, n).await?.ok_or_else(|| ApiError::not_found("revision not found"))?))
}
