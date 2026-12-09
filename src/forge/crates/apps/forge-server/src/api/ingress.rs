//! Cluster ingress profiles: the Nginx layout (standalone, active-standby,
//! active-active) on the cluster's edge nodes.
//!
//! * `GET  /api/v1/clusters/{id}/profile` — profile, last apply status, members
//! * `PUT  /api/v1/clusters/{id}/profile` — validate and save (`workspace.manage`)
//! * `POST /api/v1/clusters/{id}/profile/apply` — every edge: global Nginx
//!   config (+ keepalived)
//! * `POST /api/v1/clusters/{id}/profile/remove` — take the profile off the edges
//! * `GET  /api/v1/clusters/{id}/live` — Nginx / keepalived / VIP state per edge
//!
//! Node operations are audited `agent.command` jobs that need `proxy.manage`
//! on that node. A non-empty global custom block also needs `server.command`
//! (MFA) on every edge, to save and to apply: nginx runs it as root. The use
//! cases are in [`forge_ingress::profiles`].

use axum::Json;
use axum::extract::{Path, State};
use forge_catalog::ingress::ClusterProfile;
use forge_core::{Action, ClusterId, EntityRef};
use forge_ingress::profiles::{Actor, Profiles, custom_edges, edge_ids};
use serde_json::{Value, json};

use crate::api::areas::IngressState;
use crate::auth::Caller;
use crate::error::ApiResult;

fn actor(caller: &Caller) -> Actor {
    Actor { principal: caller.principal(), context: caller.ctx() }
}

/// A non-empty global custom block runs as root inside nginx on every edge.
async fn authorize_custom(caller: &Caller, profile: &ClusterProfile) -> ApiResult<()> {
    for e in custom_edges(profile)? {
        caller.authorize(Action::ServerCommand, EntityRef::server(e)).await?;
    }

    Ok(())
}

/// Authorizes the edges an apply or remove runs on for `proxy.manage` (and
/// `server.command` for a custom block when applying).
async fn authorize_edges(caller: &Caller, profile: &ClusterProfile, remove: bool) -> ApiResult<()> {
    let ids = Profiles::edges_to_operate(profile)?;

    for e in &ids {
        caller.authorize(Action::ProxyManage, EntityRef::server(*e)).await?;
    }

    if !remove {
        authorize_custom(caller, profile).await?;
    }

    Ok(())
}

pub async fn get(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;

    Ok(Json(state.profiles.view(id).await?))
}

pub async fn put(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(profile): Json<ClusterProfile>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::cluster(id)).await?;
    let cluster = state.profiles.check(id, &profile).await?;
    authorize_custom(&caller, &profile).await?;
    state.profiles.save(id, &profile).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_PROFILE_UPDATE,
            &EntityRef::cluster(id),
            Some(cluster.workspace_id),
            json!({ "profile": profile }),
        )
        .await;

    Ok(Json(json!({ "saved": true })))
}

pub async fn apply(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    let stored = state.profiles.stored(id, "save a profile first").await?;
    authorize_edges(&caller, &stored.profile, false).await?;
    let cluster = stored.cluster.clone();
    let out = state.profiles.apply(&actor(&caller), id, stored).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_PROFILE_APPLY,
            &EntityRef::cluster(id),
            Some(cluster.workspace_id),
            json!({ "cluster": cluster.name }),
        )
        .await;

    Ok(Json(out))
}

pub async fn remove(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    let stored = state.profiles.stored(id, "this cluster has no profile").await?;
    authorize_edges(&caller, &stored.profile, true).await?;
    let cluster = stored.cluster.clone();
    let out = state.profiles.remove(&actor(&caller), id, stored).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_PROFILE_REMOVE,
            &EntityRef::cluster(id),
            Some(cluster.workspace_id),
            json!({ "cluster": cluster.name }),
        )
        .await;

    Ok(Json(out))
}

/// Live state. Read-only commands; nodes the caller cannot manage are skipped.
pub async fn live(
    State(state): State<IngressState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;

    let Some((profile, _)) = state.profiles.load(id).await? else {
        return Ok(Json(json!({ "edges": {} })));
    };

    let mut allowed = Vec::new();

    for e in edge_ids(&profile)? {
        if caller.can(Action::ServerManage, EntityRef::server(e)).await {
            allowed.push(e);
        }
    }

    Ok(Json(state.profiles.live(&actor(&caller), &profile, &allowed).await?))
}
