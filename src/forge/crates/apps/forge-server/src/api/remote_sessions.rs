//! Open terminal and exec sessions, and revoking them (issue #5).
//!
//! * `GET /api/v1/terminal-sessions` — your open sessions; `?all=true` lists
//!   everyone's (`user.manage`).
//! * `POST /api/v1/terminal-sessions/{id}/revoke` — ends a session within a
//!   second. Its owner may revoke it, and so may anyone with `user.manage`.
//!
//! The registry lives in the server process: a session is listed while its
//! WebSocket is open, and a restart ends every session anyway.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::{Action, EntityKind, EntityRef};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::RemoteState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_remote::remote_sessions::Entry;

fn view(id: &str, e: &Entry) -> Value {
    json!({
        "id": id,
        "user_id": e.user_id,
        "user": e.user,
        "server_id": e.server_id,
        "login": e.login,
        "kind": e.kind,
        "client": e.client,
        "started_at": e.started_at,
    })
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    #[serde(default)]
    pub all: bool,
}

/// `GET /terminal-sessions`.
pub async fn list(
    State(state): State<RemoteState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    if q.all {
        caller.authorize(Action::UserManage, EntityRef::platform()).await?;
    }

    let me = caller.session.user.id;
    let mut items: Vec<(String, Entry)> =
        state.remote_sessions.snapshot().into_iter().filter(|(_, e)| q.all || e.user_id == me).collect();
    items.sort_by_key(|(_, e)| std::cmp::Reverse(e.started_at.0));

    Ok(Json(json!({ "sessions": items.iter().map(|(id, e)| view(id, e)).collect::<Vec<_>>() })))
}

/// `POST /terminal-sessions/{id}/revoke`.
pub async fn revoke(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let entry = state.remote_sessions.get(&id).ok_or_else(|| ApiError::not_found("no open session with this id"))?;
    if entry.user_id != caller.session.user.id && !caller.can(Action::UserManage, EntityRef::platform()).await {
        // Someone else's session: do not reveal that it exists.
        return Err(ApiError::not_found("no open session with this id"));
    }

    let _ = entry.revoke.send(true);
    let resource = EntityRef::new(EntityKind::Server, entry.server_id);
    caller
        .audit(
            forge_core::audit_actions::TERMINAL_REVOKE,
            &resource,
            None,
            json!({ "session": id, "owner": entry.user, "login": entry.login, "kind": entry.kind }),
        )
        .await;

    Ok(Json(json!({ "revoked": true, "session": view(&id, &entry) })))
}
