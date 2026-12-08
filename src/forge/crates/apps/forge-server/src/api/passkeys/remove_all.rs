//! `DELETE /users/{id}/passkeys`: an administrator removes every passkey of a user.

use axum::Json;
use axum::extract::{Path, State};
use forge_core::{Action, EntityKind, EntityRef, UserId};
use serde_json::{Value, json};

use super::err;
use crate::api::areas::SignInState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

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

    state.users.get_user(id).await.map_err(|_| ApiError::not_found("user not found"))?;
    let n = state.passkeys.remove_all(id).await.map_err(err)?;

    // Sessions created with a removed (perhaps stolen) passkey end too, and
    // the API keys such a session may have made.
    state.identity.revoke_all(id).await?;
    let keys = state.api_keys.delete_user_api_keys(id).await?;
    state.remote_sessions.end_user_api_keys(id);
    caller
        .audit(
            forge_core::audit_actions::AUTH_PASSKEY_REMOVE_ALL,
            &target,
            Some(ws),
            json!({ "removed": n, "sessions_revoked": true, "api_keys_revoked": keys }),
        )
        .await;

    Ok(Json(json!({ "removed": n, "api_keys_revoked": keys })))
}
