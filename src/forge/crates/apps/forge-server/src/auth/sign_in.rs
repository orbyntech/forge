//! Whether a sign-in still holds, and whether an API key counts as MFA.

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
    use forge_core::ports::{ApiKeyRepository, SessionRepository, UserRepository};
    let now = state.clock.now();
    let s = &caller.session.session;
    if s.expires_at <= now {
        return false;
    }

    if !matches!(state.store.get_user(s.user_id).await, Ok(u) if !u.disabled) {
        return false;
    }

    if let SignIn::ApiKey(key_id) = caller.sign_in() {
        return matches!(state.store.list_api_keys(s.user_id).await, Ok(keys) if keys.iter().any(|k| &k.id == key_id));
    }

    matches!(state.store.get_session(&s.id_hash).await, Ok(Some(row)) if row.expires_at > now)
}
