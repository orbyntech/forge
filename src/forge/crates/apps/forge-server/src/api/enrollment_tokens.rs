//! Unused enrollment tokens: listing and revoking them. Creating one is
//! `POST /api/v1/enrollment-tokens` in [`super::servers`].
//!
//! * `GET /api/v1/enrollment-tokens`: the workspace's tokens that have not
//!   enrolled a node and have not expired (`server.enroll` on each token's
//!   scope; others are left out). Never the secret or its hash.
//! * `DELETE /api/v1/enrollment-tokens/{id}`: revokes an unused token, so it
//!   can no longer enroll a node (`server.enroll` on its scope, the same
//!   permission that created it). Audited as `server.enrollment_token.revoke`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::Action;
use forge_core::audit_actions::SERVER_ENROLLMENT_TOKEN_REVOKE;
use forge_core::model::PendingEnrollmentToken;
use serde::Serialize;

use crate::api::areas::NodesState;
use crate::api::audit_value::audit_value;
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;

/// Audit details of a revocation.
#[derive(Serialize)]
struct RevokeDetails<'a> {
    token_id: &'a str,
}

/// `GET /enrollment-tokens`: unused, unexpired tokens the caller may manage.
pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<Vec<PendingEnrollmentToken>>> {
    let pending = state.enrolment.pending_tokens(ws).await?;
    let mut scopes = Vec::with_capacity(pending.len());

    for p in &pending {
        scopes.push(state.enrolment.token_scope(ws, p.token.environment_id).await?);
    }

    let allowed = caller.can_many(Action::ServerEnroll, scopes).await;

    Ok(Json(pending.into_iter().zip(allowed).filter_map(|(p, ok)| ok.then_some(p)).collect()))
}

/// `DELETE /enrollment-tokens/{id}`: revokes an unused token. `404` for an
/// unknown token, `409` when it already enrolled a node or expired.
pub async fn revoke(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let token = state.enrolment.token(ws, &id).await?;
    let scope = state.enrolment.token_scope(ws, token.environment_id).await?;
    caller.authorize(Action::ServerEnroll, scope.clone()).await?;
    let details = audit_value(&RevokeDetails { token_id: &token.id });

    if let Err(e) = state.enrolment.revoke_token(&token).await {
        caller.audit_failed(SERVER_ENROLLMENT_TOKEN_REVOKE, &scope, Some(ws), details, &e.to_string()).await;

        return Err(e.into());
    }

    caller.audit(SERVER_ENROLLMENT_TOKEN_REVOKE, &scope, Some(ws), details).await;

    Ok(StatusCode::NO_CONTENT)
}
