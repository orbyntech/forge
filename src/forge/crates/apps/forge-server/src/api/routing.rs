//! `GET /api/v1/clusters/{id}/routing`: a cluster's routing table, built by
//! [`forge_ingress::routing::table`].

use axum::Json;
use axum::extract::{Path, State};
use forge_core::{Action, ClusterId, EntityKind, EntityRef};
use forge_ingress::routing::table;
use serde_json::Value;

use crate::api::areas::IngressState;
use crate::auth::Caller;
use crate::error::ApiResult;

pub async fn get(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::new(EntityKind::Cluster, id)).await?;

    Ok(Json(table(&state.routing, id).await?))
}
