//! Tunnel grants: list, create and revoke.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::ports::UserRepository;
use forge_core::tunnels::{TunnelGrant, TunnelGrantRepository};
use forge_core::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{Remote, RemoteState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

use super::*;

pub(crate) fn grant_view(g: &TunnelGrant, user: &str, name: Option<&str>, now: Timestamp) -> Value {
    json!({
        "id": g.id,
        "workspace_id": g.workspace_id,
        "user_id": g.user_id,
        "user": user,
        "target": {
            "kind": g.target_kind,
            "ref": g.target_ref,
            "name": name.unwrap_or(&g.target_ref),
            "server_id": g.server_id,
            "ports": g.ports,
        },
        "server_id": g.server_id,
        "ports": g.ports,
        "created_by": g.created_by,
        "created_at": g.created_at,
        "expires_at": expiry_json(g.expires_at),
        "never_expires": g.never_expires(),
        "revoked_at": g.revoked_at,
        "note": g.note,
        "status": g.status(now),
    })
}

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
pub struct GrantsQuery {
    /// Include expired and revoked grants.
    #[serde(default)]
    pub all: bool,
    /// One user's grants.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub user: Option<UserId>,
}

/// `GET /api/v1/tunnel-grants`: the caller's grants; everyone's with
/// `access.manage`. Active ones unless `all=true`.
pub async fn list_grants(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Query(q): Query<GrantsQuery>,
) -> ApiResult<Json<Value>> {
    let admin = caller.can(Action::AccessManage, EntityRef::workspace(ws)).await;
    let me = caller.session.user.id;
    let user = if admin { q.user } else { Some(me) };
    if !admin && q.user.is_some_and(|u| u != me) {
        return Err(ApiError::forbidden("listing other people's grants needs `access.manage`"));
    }

    let now = state.clock.now();
    let grants = state.store.list_tunnel_grants(user).await?;
    let (users, names) = (user_names(&state).await?, target_names(&state, ws).await);
    let items: Vec<Value> = grants
        .iter()
        .filter(|g| q.all || g.is_active(now))
        .map(|g| {
            let user = users.get(&g.user_id).cloned().unwrap_or_else(|| g.user_id.to_string());
            grant_view(g, &user, names.get(&g.target_ref).map(String::as_str), now)
        })
        .collect();

    Ok(Json(json!({
        "grants": items,
        "allow_never_expiry": state.config.tunnels.allow_never_expiry,
        "can_never_expire": state.config.tunnels.allow_never_expiry && admin,
        "settings": settings_view(&state.config.tunnels),
    })))
}

/// Target reference → the name people know it by, from the catalogue.
pub(crate) async fn target_names(state: &Remote, ws: WorkspaceId) -> std::collections::HashMap<String, String> {
    crate::service_ports::catalogue(state, &state.envelope, ws)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|e| (e.id, e.name))
        .collect()
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewGrantRequest {
    #[schemars(with = "String")]
    pub user_id: UserId,
    /// The service or node (`raw` cannot be granted). `target.ports` limits
    /// the grant to those remote ports; `target.server_id` to one node.
    pub target: TargetSpec,
    /// Lifetime in minutes; the default is `[tunnels] default_lifetime_hours`.
    #[serde(default)]
    pub lifetime_minutes: Option<u32>,
    /// No expiry: `[tunnels] allow_never_expiry` (and `access.manage`).
    #[serde(default)]
    pub never_expires: bool,
    #[serde(default)]
    pub note: String,
}

/// `POST /api/v1/tunnel-grants` (`access.manage`, MFA).
pub async fn create_grant(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<NewGrantRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;

    if !req.target.kind.grantable() {
        return Err(ApiError::bad_request("raw ports cannot be granted; they need `network.tunnel.any`"));
    }

    let grantee = state.store.get_user(req.user_id).await.map_err(|_| ApiError::not_found("user not found"))?;
    if grantee.disabled {
        return Err(ApiError::conflict("the user is disabled"));
    }

    // Resolve the target by name; every node it runs on unless one is named.
    let hits = resolve(&state, ws, &req.target, false).await?;
    let first = &hits[0];
    if hits.iter().any(|h| h.id != first.id) {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "type": "https://docs.orbyn.dev/errors/ambiguous_target",
                "title": "ambiguous_target",
                "status": 409,
                "detail": "several services match; name one by `<environment>/<name>` or id",
                "choices": hits,
            })),
        ));
    }

    let note: String = req.note.chars().filter(|c| !c.is_control()).take(200).collect();
    let expires_at = expiry(
        &state,
        &caller,
        ws,
        "network.tunnel.grant.create",
        &EntityRef::workspace(ws),
        req.lifetime_minutes,
        req.never_expires,
        None,
    )
    .await?;
    let now = state.clock.now();
    let g = TunnelGrant {
        id: TunnelGrantId::new(),
        workspace_id: ws,
        user_id: grantee.id,
        target_kind: first.kind,
        target_ref: first.id.clone(),
        server_id: req.target.server_id,
        ports: req.target.ports.clone().unwrap_or_default(),
        created_by: caller.principal().to_string(),
        created_at: now,
        expires_at,
        revoked_at: None,
        note,
    };
    state.store.put_tunnel_grant(&g).await?;
    let user = grantee.username.clone().or_else(|| grantee.email.clone()).unwrap_or_else(|| grantee.id.to_string());
    caller
        .audit(
            forge_core::audit_actions::NETWORK_TUNNEL_GRANT_CREATE,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({
                "grant": g.id, "user_id": g.user_id, "user": user, "target": { "kind": g.target_kind, "ref": g.target_ref, "name": first.name },
                "server_id": g.server_id, "ports": g.ports, "expires_at": expiry_json(g.expires_at), "never_expires": g.never_expires(),
            }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(grant_view(&g, &user, Some(&first.name), now))))
}

/// `DELETE /api/v1/tunnel-grants/{id}` (`access.manage`): revokes the grant
/// and closes every open tunnel it allowed.
pub async fn revoke_grant(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<TunnelGrantId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let mut g = state
        .store
        .get_tunnel_grant(id)
        .await?
        .filter(|g| g.workspace_id == ws)
        .ok_or_else(|| ApiError::not_found("grant not found"))?;

    if g.revoked_at.is_none() {
        g.revoked_at = Some(state.clock.now());
        state.store.put_tunnel_grant(&g).await?;
    }

    let live: Vec<String> =
        state.tunnels.list().into_iter().filter(|t| t.target.grant_id == Some(id)).map(|t| t.id).collect();

    for t in &live {
        end_tunnel(&state, t, "access_withdrawn").await;
    }

    caller
        .audit(
            forge_core::audit_actions::NETWORK_TUNNEL_GRANT_REVOKE,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "grant": id, "user_id": g.user_id, "target": { "kind": g.target_kind, "ref": g.target_ref }, "tunnels_closed": live }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
