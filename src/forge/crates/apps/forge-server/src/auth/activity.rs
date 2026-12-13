//! Records a session's last use (time, user agent, client address) for the
//! session list (`GET /api/v1/me/sessions`).

use axum::http::header;
use axum::http::request::Parts;
use forge_core::model::Session;

use crate::state::AppState;

/// Records that `session` made this request; at most once a minute per
/// session, and never failing the request.
pub(super) async fn record(state: &AppState, parts: &Parts, session: &Session, ip: Option<&String>) {
    let user_agent = parts.headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());

    state.tenancy.session_activity.touch(session, user_agent, ip.cloned()).await;
}
