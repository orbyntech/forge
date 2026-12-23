//! One service of a stack in a swarm: scale, restart, roll back and logs.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_catalog::swarm::{StackServiceAction, SwarmOp};
use forge_core::{Action, StackId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{AUDIT_STACK_SERVICE, principal, swarm_stack};
use crate::api::areas::StacksState;
use crate::api::stacks::ns_ref;
use crate::auth::Caller;
use crate::error::ApiResult;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StackServiceInput {
    /// `{"kind": "scale", "replicas": 3}`, `{"kind": "restart"}` or `{"kind": "rollback"}`.
    #[serde(flatten)]
    #[schemars(with = "serde_json::Value")]
    pub action: StackServiceAction,
}

pub async fn stack_service(
    State(state): State<StacksState>,
    caller: Caller,
    Path((id, service)): Path<(StackId, String)>,
    Json(req): Json<StackServiceInput>,
) -> ApiResult<StatusCode> {
    let (stack, _) = swarm_stack(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;
    let namespace = state.swarm_stacks.namespace(&stack).await?;
    let details = json!({ "stack": stack.name, "service": service, "action": req.action });
    let op = SwarmOp::StackServiceAction { namespace, service, action: req.action };

    if let Err(e) = state.swarm_stacks.service_op(&stack, &principal(&caller), op).await {
        caller
            .audit_failed(
                AUDIT_STACK_SERVICE,
                &ns_ref(stack.environment_id),
                Some(stack.workspace_id),
                details,
                &e.to_string(),
            )
            .await;
        return Err(e.into());
    }

    caller.audit(AUDIT_STACK_SERVICE, &ns_ref(stack.environment_id), Some(stack.workspace_id), details).await;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogsQuery {
    #[serde(default)]
    pub tail: Option<u32>,
}

#[derive(Debug, Deserialize, Serialize, schemars::JsonSchema)]
pub struct Logs {
    pub logs: String,
}

pub async fn stack_service_logs(
    State(state): State<StacksState>,
    caller: Caller,
    Path((id, service)): Path<(StackId, String)>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<Logs>> {
    let (stack, _) = swarm_stack(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;
    let namespace = state.swarm_stacks.namespace(&stack).await?;
    let tail = q.tail.unwrap_or(200).clamp(1, 10_000);
    let v = state
        .swarm_stacks
        .service_op(&stack, &principal(&caller), SwarmOp::StackServiceLogs { namespace, service, tail })
        .await?;

    Ok(Json(serde_json::from_value(v).map_err(forge_core::DomainError::internal)?))
}
