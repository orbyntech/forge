//! How a stack in a swarm is doing.

use axum::Json;
use axum::extract::{Path, State};
use forge_catalog::swarm_stack::StackStatus;
use forge_core::{Action, ClusterId, StackId};
use serde::Serialize;

use super::{principal, swarm_stack};
use crate::api::areas::StacksState;
use crate::api::stacks::ns_ref;
use crate::auth::Caller;
use crate::error::ApiResult;

/// A stack in a swarm: where it runs and how it is doing.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct StackSwarmView {
    #[schemars(with = "String")]
    pub cluster_id: ClusterId,
    pub namespace: String,
    pub revision: i64,
    pub deployed_revision: i64,
    #[schemars(with = "Option<serde_json::Value>")]
    pub status: Option<StackStatus>,
    pub status_error: Option<String>,
    /// What the policy says about the latest revision.
    #[schemars(with = "Vec<serde_json::Value>")]
    pub findings: Vec<forge_catalog::stacks::Finding>,
    pub findings_error: Option<String>,
    /// The latest revision needs `stack.privileged`.
    pub privileged: bool,
}

pub async fn stack_get(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<Json<StackSwarmView>> {
    let (stack, cluster) = swarm_stack(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;
    let who = principal(&caller);

    let (status, status_error) = match state.swarm_stacks.status(&stack, &who).await {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e.to_string())),
    };

    let (findings, privileged, findings_error) =
        match state.swarm_stacks.prepare(&stack, stack.revision, true, &who).await {
            Ok(p) => (p.report.findings, p.report.privileged, None),
            Err(e) => (Vec::new(), false, Some(e.to_string())),
        };

    Ok(Json(StackSwarmView {
        cluster_id: cluster,
        namespace: state.swarm_stacks.namespace(&stack).await?,
        revision: stack.revision,
        deployed_revision: stack.deployed_revision,
        status,
        status_error,
        findings,
        findings_error,
        privileged,
    }))
}
