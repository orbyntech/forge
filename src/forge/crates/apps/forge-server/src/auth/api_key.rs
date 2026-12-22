//! Callers that authenticate with a personal API key or a service-account
//! token (`Authorization: Bearer fk_…`).

use forge_core::model::SessionKind;
use forge_identity::AuthenticatedSession;

use super::{Caller, SignIn, token_mfa};
use crate::error::ApiError;
use crate::state::AppState;

/// Authenticates `Authorization: Bearer fk_…` (personal API key or
/// service-account token). The key acts as its owner without a second
/// factor: where MFA is required, MFA-guarded actions (terminal, package
/// installs, node onboarding…) are possible only with a key marked elevated,
/// and only while `[security] allow_elevated_tokens` is on (D-097); where the
/// operator turned MFA off, a key counts as verified like a browser session
/// (D-064). Connector tokens never do (D-063).
pub(super) async fn api_key_caller(state: &AppState, token: &str) -> Result<Caller, ApiError> {
    use forge_core::ports::{ApiKeyRepository, UserRepository};
    let hash = forge_secrets::crypto::sha256_hex(token.as_bytes());
    let key = state.store.api_key_by_hash(&hash).await?.ok_or_else(ApiError::unauthorized)?;
    let now = state.clock.now();
    if key.expires_at.is_some_and(|e| e <= now) {
        return Err(ApiError::unauthorized());
    }

    let user = state.store.get_user(key.user_id).await.map_err(|_| ApiError::unauthorized())?;

    // A disabled user, or a service account whose owner is disabled (D-284;
    // the policy engine holds both in memory), signs in with nothing.
    if user.disabled || forge_core::permissions::PrincipalLiveness::is_inactive(state.policy.as_ref(), user.id) {
        return Err(ApiError::unauthorized());
    }

    let _ = state.store.touch_api_key(&key.id, now).await;
    let elevated = key.elevated && state.config.elevated_tokens_allowed();
    let session = forge_core::model::Session {
        // A stand-in: no session row exists. Code tells API keys apart by
        // `Caller::sign_in`, never by this value.
        id_hash: format!("apikey:{}", key.id),
        user_id: user.id,
        kind: SessionKind::Bearer,
        csrf_hash: None,
        refresh_hash: None,
        mfa: token_mfa(state.sign_in.mfa_policy.required(), key.elevated, state.config.elevated_tokens_allowed()),
        created_at: key.created_at,
        expires_at: key.expires_at.unwrap_or(forge_core::Timestamp(i64::MAX)),
        connection_id: None,
    };

    Ok(Caller {
        sign_in: SignIn::ApiKey(key.id.clone()),
        session: AuthenticatedSession { user, session, connection: None },
        state: state.clone(),
        via: None,
        // Never a real second factor: the audit shows "token (elevated)".
        factor_verified: false,
        elevated_token: elevated,
        ceiling: key.restrictions.map(std::sync::Arc::new),
        // Set by the extractor, which has the request.
        source_ip: None,
    })
}
