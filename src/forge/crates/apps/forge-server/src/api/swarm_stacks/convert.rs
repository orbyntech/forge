//! Converting a cluster between the default mode and Swarm.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::model::ClusterMode;
use forge_core::{Action, ClusterId, EntityRef};
use forge_stacks::swarm_stacks::ConvertCheck;
use serde::Deserialize;
use serde_json::json;

use super::{AUDIT_CONVERT, principal};
use crate::api::areas::StacksState;
use crate::auth::Caller;
use crate::error::ApiResult;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertInput {
    /// `swarm` or `default`.
    #[schemars(with = "String")]
    pub to: ClusterMode,
}

pub async fn convert_check(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Query(q): Query<ConvertInput>,
) -> ApiResult<Json<ConvertCheck>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;

    Ok(Json(state.swarm_stacks.convert_check(id, q.to).await?))
}

pub async fn convert(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<ConvertInput>,
) -> ApiResult<Json<ConvertCheck>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::cluster(id)).await?;
    caller.authorize(Action::SwarmManage, EntityRef::cluster(id)).await?;
    let details = json!({ "to": req.to.as_str() });

    match state.swarm_stacks.convert(id, req.to, &principal(&caller)).await {
        Ok(check) => {
            caller
                .audit(AUDIT_CONVERT, &EntityRef::cluster(id), None, json!({ "from": check.from, "to": check.to }))
                .await;
            Ok(Json(check))
        }
        Err(e) => {
            caller.audit_failed(AUDIT_CONVERT, &EntityRef::cluster(id), None, details, &e.to_string()).await;
            Err(e.into())
        }
    }
}
