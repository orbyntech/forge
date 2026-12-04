//! Limits and helpers shared by the tunnel handlers.

use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use forge_core::ports::UserRepository;
use forge_core::*;
use serde_json::{Value, json};

use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;
use crate::state::AppState;
use crate::tunnels::{Limits, Refusal};

/// How often a tunnel re-checks its owner's access.
pub(crate) const RECHECK: Duration = Duration::from_secs(15);
/// How long a connection waits for its node to dial back.
pub(crate) const DIAL_WAIT: Duration = Duration::from_secs(20);
/// Largest WebSocket frame accepted from the CLI.
pub(crate) const MAX_FRAME: usize = 256 * 1024;
/// Rows the history list returns at most.
pub(crate) const HISTORY_LIMIT: u32 = 200;
/// The control socket sleeps at most this long before re-reading the expiry
/// (a never-expiring tunnel has no finite deadline).
pub(crate) const MAX_SLEEP: Duration = Duration::from_secs(24 * 3600);

pub(crate) fn server_ref(id: ServerId) -> EntityRef {
    EntityRef::new(EntityKind::Server, id)
}

pub(crate) fn ws_ref(id: WorkspaceId) -> EntityRef {
    EntityRef::new(EntityKind::Workspace, id)
}

pub(crate) fn limits(state: &AppState) -> Limits {
    let t = &state.config.tunnels;
    Limits {
        per_user: t.max_per_user as usize,
        per_node: t.max_connections_per_node as usize,
        global: t.max_connections as usize,
    }
}

pub(crate) fn refusal(r: &Refusal) -> ApiError {
    match r {
        Refusal::Gone => ApiError::not_found("no open tunnel with this id"),
        _ => ApiError::new(StatusCode::CONFLICT, "tunnel_limit", r.to_string()),
    }
}

/// `expires_at` for JSON: `null` when it never expires.
pub(crate) fn expiry_json(t: Timestamp) -> Value {
    if t >= NEVER_EXPIRES { Value::Null } else { json!(t.0) }
}

/// `[tunnels]` as clients need it (`GET /settings`, the lists).
#[must_use]
pub fn settings_view(state: &AppState) -> Value {
    let t = &state.config.tunnels;
    json!({
        "allow_never_expiry": t.allow_never_expiry,
        "default_lifetime_minutes": t.default_lifetime_hours * 60,
        "max_lifetime_minutes": t.max_lifetime_hours * 60,
        "max_per_user": t.max_per_user,
    })
}

/// The checks every tunnel request makes: a person (no AI connector), and
/// the Origin guard for WebSockets.
pub(crate) fn person(caller: &Caller, origin: &RequestOrigin, headers: &HeaderMap, state: &AppState) -> ApiResult<()> {
    if caller.session.session.connection_id.is_some() {
        return Err(ApiError::forbidden("AI connectors cannot open port tunnels"));
    }

    if !crate::request_origin::origin_header_ok(state, origin, headers) {
        return Err(ApiError::forbidden("origin not allowed"));
    }

    Ok(())
}

/// A `{"type": "refresh", "token": "<access token>"}` frame: the session the
/// token names, when it is a live sign-in of the same user with the same
/// second-factor state. Returns its id.
pub(crate) async fn refreshed(state: &AppState, caller: &Caller, text: &str) -> Option<String> {
    use forge_core::ports::SessionRepository;
    let v: Value = serde_json::from_str(text).ok()?;
    if v["type"] != "refresh" {
        return None;
    }

    let token = v["token"].as_str().filter(|t| t.len() <= 512)?;
    let hash = forge_secrets::crypto::sha256_hex(token.as_bytes());

    // Fails closed: a failed read refuses the refresh.
    let s = state.store.get_session(&hash).await.ok()??;
    let same = s.user_id == caller.session.user.id
        && s.expires_at > state.clock.now()
        && s.connection_id.is_none()
        && s.mfa == caller.session.session.mfa;

    same.then_some(hash)
}

/// The owner's session or API key still exists.
pub(crate) async fn session_alive(state: &AppState, caller: &Caller, session: &str) -> bool {
    use forge_core::ports::{ApiKeyRepository, SessionRepository};
    let now = state.clock.now();

    match session.strip_prefix("apikey:") {
        Some(key) => {
            let user = caller.session.user.id;
            let enabled = state.store.get_user(user).await.is_ok_and(|u| !u.disabled);
            enabled
                && state
                    .store
                    .list_api_keys(user)
                    .await
                    .is_ok_and(|keys| keys.iter().any(|k| k.id == key && k.expires_at.is_none_or(|e| e > now)))
        }
        None => matches!(state.store.get_session(session).await, Ok(Some(s)) if s.expires_at > now),
    }
}
