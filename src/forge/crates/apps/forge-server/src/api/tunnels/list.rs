//! Listing and closing tunnels.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::ports::{ServerRepository, UserRepository};
use forge_core::tunnels::TunnelRepository;
use forge_core::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    /// Everyone's tunnels (`user.manage`).
    #[serde(default)]
    pub all: bool,
    /// `open` (default), `closed` (history, newest first) or `all`.
    #[serde(default)]
    pub state: Option<String>,
}

/// Display names by id, for lists.
pub(crate) type NameMap<K> = std::collections::HashMap<K, String>;

/// Display names of users, for lists.
pub(crate) async fn user_names(state: &Remote) -> forge_core::DomainResult<NameMap<UserId>> {
    Ok(state
        .store
        .list_users()
        .await?
        .into_iter()
        .map(|u| (u.id, u.username.clone().or_else(|| u.email.clone()).unwrap_or_else(|| u.id.to_string())))
        .collect())
}

pub(crate) async fn node_names(state: &Remote) -> forge_core::DomainResult<NameMap<ServerId>> {
    let servers = state.store.list_servers(None).await?;
    let refs: Vec<&forge_core::model::Server> = servers.iter().collect();
    let ws = servers.first().map(|s| s.workspace_id);
    let stored = match ws {
        Some(ws) => crate::names::stored_labels(state, ws).await.map_err(forge_core::DomainError::internal)?,
        None => Default::default(),
    };

    Ok(crate::names::node_labels(&refs, &stored).into_iter().map(|(id, l)| (id, l.label)).collect())
}

/// `GET /api/v1/tunnels`.
pub async fn list(
    State(state): State<RemoteState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    if q.all {
        caller.authorize(Action::UserManage, EntityRef::platform()).await?;
    }

    let me = caller.session.user.id;
    let which = q.state.as_deref().unwrap_or("open");
    if !matches!(which, "open" | "closed" | "all") {
        return Err(ApiError::bad_request("state is open, closed or all"));
    }

    let mut items: Vec<Value> = Vec::new();

    if which != "closed" {
        items.extend(state.tunnels.list().iter().filter(|t| t.claimed && (q.all || t.user_id == me)).map(view));
    }

    if which != "open" {
        let rows = state.store.list_tunnels((!q.all).then_some(me), HISTORY_LIMIT).await?;
        let (users, nodes) = (user_names(&state).await?, node_names(&state).await?);

        for r in rows {
            if r.closed_at.is_none() {
                // Open in the store but gone from the registry: never claimed
                // (dropped after 30 s). Record that now.
                if state.tunnels.get(&r.id).is_none() {
                    let _ =
                        state.store.close_tunnel(&r.id, state.clock.now(), "unclaimed", r.bytes_up, r.bytes_down).await;
                }

                continue;
            }

            let user = users.get(&r.user_id).cloned().unwrap_or_else(|| r.user_id.to_string());
            let node = nodes.get(&r.server_id).cloned().unwrap_or_default();
            items.push(row_view(&r, &user, &node));
        }
    }

    Ok(Json(json!({ "tunnels": items, "settings": settings_view(&state.config.tunnels) })))
}

/// `DELETE /api/v1/tunnels/{id}`: closes a tunnel and its connections.
pub async fn close(State(state): State<RemoteState>, caller: Caller, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let t = state.tunnels.get(&id).ok_or_else(|| ApiError::not_found("no open tunnel with this id"))?;
    if t.user_id != caller.session.user.id && !caller.can(Action::UserManage, EntityRef::platform()).await {
        return Err(ApiError::not_found("no open tunnel with this id"));
    }

    end_tunnel(&state, &id, "closed").await;
    caller
        .audit(
            forge_core::audit_actions::NETWORK_TUNNEL_REVOKE,
            &EntityRef::server(t.server_id),
            Some(t.workspace_id),
            json!({ "tunnel": id, "owner": t.user, "target": target_json(&t.target), "port": t.port }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
