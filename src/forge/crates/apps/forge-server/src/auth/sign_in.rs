//! Whether a sign-in still holds, and whether an API key counts as MFA.

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::model::Session;
use forge_core::sign_in::SignInLiveness;

use super::{Caller, SignIn};

/// Whether an API key counts as MFA-verified: always where MFA is off for
/// the server, otherwise only an elevated key while the policy allows them.
#[must_use]
pub fn token_mfa(mfa_required: bool, elevated: bool, allow_elevated: bool) -> bool {
    !mfa_required || (elevated && allow_elevated)
}

/// Whether the sign-in behind `caller` still exists and has not expired:
/// the session row (or the API key) is there, and the user is not
/// disabled. Long-lived connections (events, terminals) re-check it.
pub async fn still_signed_in(state: &crate::platform::Platform, caller: &Caller) -> bool {
    signed_in(state, &caller.session.session, caller.sign_in()).await
}

/// [`still_signed_in`] for a session and what it signed in with.
async fn signed_in(state: &crate::platform::Platform, s: &Session, sign_in: &SignIn) -> bool {
    use forge_core::ports::{ApiKeyRepository, SessionRepository, UserRepository};
    let now = state.clock.now();
    if s.expires_at <= now {
        return false;
    }

    if !matches!(state.store.get_user(s.user_id).await, Ok(u) if !u.disabled) {
        return false;
    }

    // A service account stops with its owner (D-284).
    use forge_core::permissions::PermissionRepository;

    match state.store.get_service_account(s.user_id).await {
        Ok(None) => {}
        Ok(Some(sa)) if matches!(state.store.get_user(sa.owner_id).await, Ok(o) if !o.disabled) => {}
        Ok(Some(_)) | Err(_) => return false,
    }

    if let SignIn::ApiKey(key_id) = sign_in {
        return matches!(state.store.list_api_keys(s.user_id).await, Ok(keys) if keys.iter().any(|k| &k.id == key_id));
    }

    matches!(state.store.get_session(&s.id_hash).await, Ok(Some(row)) if row.expires_at > now)
}

/// [`SignInLiveness`] over the platform.
#[derive(Debug)]
pub struct PlatformSignIns(pub Arc<crate::platform::Platform>);

#[async_trait]
impl SignInLiveness for PlatformSignIns {
    async fn still_signed_in(&self, session: &Session, sign_in: &SignIn) -> bool {
        signed_in(&self.0, session, sign_in).await
    }
}
