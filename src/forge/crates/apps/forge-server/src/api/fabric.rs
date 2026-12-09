//! Forge network fabric: each cluster's subnet, address plan and internal
//! domain, managed by Forge itself (no Swarm / K3s IPAM).
//!
//! * `GET    /api/v1/clusters/{id}/fabric` — spec, layout, leases, pins, status
//! * `POST   /api/v1/clusters/{id}/fabric/suggest` — next free subnet + default domain
//! * `PUT    /api/v1/clusters/{id}/fabric` — validate, allocate and save (`workspace.manage`)
//! * `DELETE /api/v1/clusters/{id}/fabric` — remove (`workspace.manage`)
//!
//! The rules live in [`forge_nodes::fabric`]; these handlers authorize,
//! call it, audit and answer.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_catalog::fabric::FabricSpec;
use forge_core::model::FabricRecord;
use forge_core::node_jobs::AppliedBy;
use forge_core::{Action, ClusterId, EntityKind, EntityRef, ServerId, WorkspaceId};
use serde_json::{Value, json};

use crate::api::areas::{NodesArea, NodesState};
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;

/// Recompute and store the leases of a cluster's fabric (no-op without one).
/// Called when cluster membership changes.
pub async fn reallocate(state: &NodesArea, cluster: ClusterId) -> ApiResult<Option<FabricRecord>> {
    Ok(state.fabric.reallocate(cluster).await?)
}

pub async fn get(State(state): State<NodesState>, caller: Caller, Path(id): Path<ClusterId>) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    let view = state.fabric.view(id).await?;
    let members: Vec<Value> = view
        .members
        .iter()
        .map(|(n, address)| {
            json!({
                "id": n.id,
                "name": n.display_name.clone().unwrap_or_else(|| n.hostname.clone()),
                "address": address,
                "status": n.status,
                "os": n.os,
            })
        })
        .collect();
    let services: Vec<Value> =
        view.services.iter().map(|s| json!({ "id": s.id, "name": s.name, "environment": s.environment })).collect();

    let Some(rec) = view.record else {
        return Ok(Json(json!({ "spec": null, "members": members, "services": services })));
    };

    // A spec that does not parse shows without a layout.
    let spec: Option<FabricSpec> = serde_json::from_value(rec.spec.clone()).ok();

    // The retired routed mode is shown as the mesh it becomes on apply.
    let mut shown = rec.spec.clone();
    if shown.get("mode").and_then(Value::as_str) == Some("routed") {
        shown["mode"] = json!("mesh");
    }

    Ok(Json(json!({
        "spec": shown,
        "layout": spec.map(|s| s.layout()),
        "pins": rec.pins,
        "leases": rec.leases,
        "status": rec.status,
        "updated_at": rec.updated_at,
        "members": members,
        "services": services,
    })))
}

pub async fn suggest(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<forge_api_types::fabric::SuggestInput>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    let c = state.fabric.cluster(id).await?;

    suggestion(&state, c.workspace_id, Some(id), &c.name, req.prefix).await
}

/// `POST /api/v1/fabric/suggest`: the same, for a cluster not created yet.
pub async fn suggest_new(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::fabric::SuggestInput>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    suggestion(&state, ws, None, req.name.as_deref().unwrap_or("cluster"), req.prefix).await
}

async fn suggestion(
    state: &NodesArea,
    ws: WorkspaceId,
    except: Option<ClusterId>,
    name: &str,
    prefix: u8,
) -> ApiResult<Json<Value>> {
    let s = state.fabric.suggest(ws, except, name, prefix).await?;
    let taken: Vec<Value> = s.taken.iter().map(|(c, why)| json!({ "subnet": c, "by": why })).collect();

    Ok(Json(json!({
        "subnet": s.subnet,
        "pool": s.pool,
        "domain": s.domain,
        "taken": taken,
    })))
}

pub async fn put(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<forge_nodes::fabric::FabricInput>,
) -> ApiResult<Json<Value>> {
    let target = EntityRef::cluster(id);
    caller.authorize(Action::WorkspaceManage, target.clone()).await?;
    let c = state.fabric.cluster(id).await?;
    let saved = state.fabric.save(&c, &req).await?;
    caller
        .audit(
            forge_core::audit_actions::FABRIC_UPDATE,
            &target,
            Some(c.workspace_id),
            json!({ "subnet": req.spec.subnet, "mode": req.spec.mode, "domain": req.spec.domain, "pins": req.pins.len(), "moved": saved.moved }),
        )
        .await;
    let moving = state.fabric.redeploy_nodes(&saved).await?;

    Ok(Json(json!({
        "leases": saved.leases,
        "restarts_containers": !moving.is_empty(),
        "redeploy_nodes": moving,
    })))
}

/// Members must allow `server.command` (MFA) for the caller: applying
/// changes host networking on each of them.
async fn authorize_members(
    state: &NodesArea,
    caller: &Caller,
    cluster: ClusterId,
) -> ApiResult<Vec<forge_core::model::Server>> {
    let members = state.fabric.members(cluster).await?;

    for m in &members {
        caller.authorize(Action::ServerCommand, EntityRef::new(EntityKind::Server, m.id)).await?;
    }

    Ok(members)
}

/// `POST /clusters/{id}/fabric/apply`: bring every member to the plan. The
/// reconciler then keeps them there, acting as this caller.
pub async fn apply(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    let target = EntityRef::cluster(id);
    caller.authorize(Action::WorkspaceManage, target.clone()).await?;
    let c = state.fabric.cluster(id).await?;
    let members = authorize_members(&state, &caller, id).await?;
    let by = AppliedBy { principal: caller.principal(), context: caller.ctx(), at: state.clock.now() };
    state.fabric.apply(id, &by).await?;
    caller
        .audit(
            forge_core::audit_actions::FABRIC_APPLY,
            &target,
            Some(c.workspace_id),
            json!({ "nodes": members.len() }),
        )
        .await;
    state.fabric_reconciler.start(id);

    Ok(Json(json!({ "nodes": members.len() })))
}

/// `POST /clusters/{id}/fabric/nodes/{node}/resync`: retry one node now.
pub async fn resync(
    State(state): State<NodesState>,
    caller: Caller,
    Path((id, node)): Path<(ClusterId, ServerId)>,
) -> ApiResult<StatusCode> {
    let target = EntityRef::cluster(id);
    caller.authorize(Action::WorkspaceManage, target.clone()).await?;
    caller.authorize(Action::ServerCommand, EntityRef::new(EntityKind::Server, node)).await?;
    let c = state.fabric.cluster(id).await?;
    state.fabric.resync(id, node).await?;
    caller
        .audit(forge_core::audit_actions::FABRIC_RESYNC, &target, Some(c.workspace_id), json!({ "server_id": node }))
        .await;
    state.fabric_reconciler.start(id);

    Ok(StatusCode::ACCEPTED)
}

/// Removes the plan; when it was applied, also takes the mesh off every
/// online member (best effort; offline nodes keep a dead interface until removed by hand).
pub async fn delete(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    let target = EntityRef::cluster(id);
    caller.authorize(Action::WorkspaceManage, target.clone()).await?;
    let c = state.fabric.cluster(id).await?;
    let members =
        if state.fabric.applied(id).await? { authorize_members(&state, &caller, id).await? } else { Vec::new() };
    let principal = caller.principal();
    let left = state.fabric.remove(id, (&principal, caller.ctx()), &members).await?;
    caller
        .audit(forge_core::audit_actions::FABRIC_DELETE, &target, Some(c.workspace_id), json!({ "not_cleaned": left }))
        .await;

    Ok(Json(json!({ "not_cleaned": left })))
}
