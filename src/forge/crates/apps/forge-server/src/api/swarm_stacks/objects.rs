//! Swarm secrets and configs: list, put a version, remove and prune.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_catalog::swarm_stack::{ObjectKind, SwarmObject};
use forge_core::{Action, ClusterId, EntityRef, VaultItemId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{AUDIT_OBJECT_PRUNE, AUDIT_OBJECT_PUT, AUDIT_OBJECT_REMOVE, principal};
use crate::api::areas::StacksState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct KindQuery {
    #[schemars(with = "String")]
    pub kind: ObjectKind,
}

pub async fn objects(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Query(q): Query<KindQuery>,
) -> ApiResult<Json<Vec<SwarmObject>>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    state.swarm.swarm_cluster(id).await?;

    Ok(Json(state.swarm_stacks.objects(id, q.kind, &principal(&caller)).await?))
}

/// A new secret or config, or the next version of one. Give either `value`
/// or `vault_item_id` (a credential vault item: administrators, with MFA).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObjectInput {
    #[schemars(with = "String")]
    pub kind: ObjectKind,
    pub name: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub vault_item_id: Option<VaultItemId>,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ObjectPut {
    pub docker_name: String,
    pub version: u32,
}

pub async fn put_object(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<ObjectInput>,
) -> ApiResult<(StatusCode, Json<ObjectPut>)> {
    caller.authorize(Action::SwarmManage, EntityRef::cluster(id)).await?;
    let c = state.swarm.swarm_cluster(id).await?;

    let value = match (req.value, req.vault_item_id) {
        (Some(v), None) => v.into_bytes(),
        (None, Some(item)) => {
            state.vault.authorize_item_attach(&caller, c.workspace_id, item, AUDIT_OBJECT_PUT).await?;
            state.vault.open_item(&state.envelope, c.workspace_id, item).await?
        }
        _ => return Err(ApiError::bad_request("give either `value` or `vault_item_id`")),
    };

    // The value is never part of the audit record.
    let details = json!({ "kind": req.kind.as_str(), "name": req.name, "from_vault": req.vault_item_id });

    match state.swarm_stacks.put_object(id, req.kind, &req.name, &value, &principal(&caller)).await {
        Ok((docker_name, version)) => {
            caller.audit(AUDIT_OBJECT_PUT, &EntityRef::cluster(id), Some(c.workspace_id), details).await;
            Ok((StatusCode::CREATED, Json(ObjectPut { docker_name, version })))
        }
        Err(e) => {
            caller
                .audit_failed(AUDIT_OBJECT_PUT, &EntityRef::cluster(id), Some(c.workspace_id), details, &e.to_string())
                .await;
            Err(e.into())
        }
    }
}

pub async fn remove_object(
    State(state): State<StacksState>,
    caller: Caller,
    Path((id, kind, name)): Path<(ClusterId, ObjectKind, String)>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::SwarmManage, EntityRef::cluster(id)).await?;
    let c = state.swarm.swarm_cluster(id).await?;
    let details = json!({ "kind": kind.as_str(), "docker_name": name });

    if let Err(e) = state.swarm_stacks.remove_object(id, kind, &name, &principal(&caller)).await {
        caller
            .audit_failed(AUDIT_OBJECT_REMOVE, &EntityRef::cluster(id), Some(c.workspace_id), details, &e.to_string())
            .await;
        return Err(e.into());
    }

    caller.audit(AUDIT_OBJECT_REMOVE, &EntityRef::cluster(id), Some(c.workspace_id), details).await;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PruneInput {
    #[schemars(with = "String")]
    pub kind: ObjectKind,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Pruned {
    pub removed: Vec<String>,
}

pub async fn prune_objects(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<PruneInput>,
) -> ApiResult<Json<Pruned>> {
    caller.authorize(Action::SwarmManage, EntityRef::cluster(id)).await?;
    let c = state.swarm.swarm_cluster(id).await?;

    match state.swarm_stacks.prune_objects(id, req.kind, &principal(&caller)).await {
        Ok(removed) => {
            let details = json!({ "kind": req.kind.as_str(), "removed": removed });
            caller.audit(AUDIT_OBJECT_PRUNE, &EntityRef::cluster(id), Some(c.workspace_id), details).await;
            Ok(Json(Pruned { removed }))
        }
        Err(e) => {
            let details = json!({ "kind": req.kind.as_str() });
            caller
                .audit_failed(
                    AUDIT_OBJECT_PRUNE,
                    &EntityRef::cluster(id),
                    Some(c.workspace_id),
                    details,
                    &e.to_string(),
                )
                .await;
            Err(e.into())
        }
    }
}
