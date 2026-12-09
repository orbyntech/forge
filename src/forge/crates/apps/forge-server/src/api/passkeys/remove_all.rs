//! `DELETE /users/{id}/passkeys`: an administrator removes every passkey of a user.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::{Action, EntityKind, EntityRef, UserId};
use serde_json::{Value, json};

use super::err;
use crate::api::areas::SignInState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// The audit details of a removal: how many passkeys went, and how far the
/// revocations got (`api_keys_revoked` is the count on success).
fn steps(removed: u64, sessions_revoked: bool, api_keys_revoked: impl serde::Serialize) -> Value {
    json!({ "removed": removed, "sessions_revoked": sessions_revoked, "api_keys_revoked": api_keys_revoked })
}

/// A missing user is a 404; any other lookup failure is reported as itself.
fn user_lookup_error(e: forge_core::DomainError) -> ApiError {
    match e {
        forge_core::DomainError::NotFound(_) => ApiError::not_found("user not found"),
        e => ApiError::from(e),
    }
}

/// Recovery: removes every passkey of a user and signs them out everywhere.
/// Platform-wide `user.manage` (accounts are platform-wide: a workspace
/// administrator must not strip a platform administrator's keys) and an
/// MFA session.
pub async fn remove_all(
    State(state): State<SignInState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<UserId>,
) -> ApiResult<Json<Value>> {
    let target = EntityRef::new(EntityKind::User, id);
    caller.authorize(Action::UserManage, EntityRef::platform()).await?;

    if !caller.ctx().mfa {
        caller
            .audit_denied(
                forge_core::audit_actions::AUTH_PASSKEY_REMOVE_ALL,
                &target,
                Some(ws),
                "an MFA session is required",
            )
            .await;
        return Err(ApiError::step_up_required("removing someone's passkeys needs an MFA session"));
    }

    // Every failure from here on is audited with the steps already done.
    let (who, what) = (&caller, &target);
    let failed = |details: Value, error: String| async move {
        who.audit_failed(forge_core::audit_actions::AUTH_PASSKEY_REMOVE_ALL, what, Some(ws), details, &error).await;
    };

    if let Err(e) = state.users.get_user(id).await.map_err(user_lookup_error) {
        if e.status != StatusCode::NOT_FOUND {
            failed(steps(0, false, false), e.message.clone()).await;
        }

        return Err(e);
    }

    let n = match state.passkeys.remove_all(id).await {
        Ok(n) => n,
        Err(e) => {
            let e = err(e);
            failed(steps(0, false, false), e.message.clone()).await;

            return Err(e);
        }
    };

    // Sessions created with a removed (perhaps stolen) passkey end too, and
    // the API keys such a session may have made. Not atomic, and safe to
    // repeat: a failure leaves sessions or keys alive, and a surviving session
    // may add a passkey; running the removal again removes it and repeats
    // both revocations.
    if let Err(e) = state.identity.revoke_all(id).await.map_err(ApiError::from) {
        failed(steps(n, false, false), e.message.clone()).await;

        return Err(e);
    }

    let keys = match state.api_keys.delete_user_api_keys(id).await.map_err(ApiError::from) {
        Ok(keys) => keys,
        Err(e) => {
            failed(steps(n, true, false), e.message.clone()).await;

            return Err(e);
        }
    };

    state.remote_sessions.end_user_api_keys(id);
    caller.audit(forge_core::audit_actions::AUTH_PASSKEY_REMOVE_ALL, &target, Some(ws), steps(n, true, keys)).await;

    Ok(Json(json!({ "removed": n, "api_keys_revoked": keys })))
}

#[cfg(test)]
mod tests;
