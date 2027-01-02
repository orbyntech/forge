//! `PUT /api/v1/server/mfa/methods`: which second factors people may set up
//! (D-306), and the checks the sign-in handlers make for it.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_core::UserId;
use forge_identity::mfa_methods::{AUDIT_UPDATE, Methods, MethodsError};

use super::server_settings::{changed, guard};
use crate::api::areas::{AdminState, SignIn};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;

fn off(message: &str) -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, crate::error_codes::MFA_METHOD_OFF, message)
}

/// Refuses to set up an authenticator app while codes are off.
pub(super) fn may_add_app(state: &SignIn) -> ApiResult<()> {
    if state.mfa_methods.get().totp {
        return Ok(());
    }

    Err(off("this server no longer accepts new authenticator apps; add a passkey instead"))
}

/// Refuses to register a passkey while passkeys are off.
pub(super) fn may_add_passkey(state: &SignIn) -> ApiResult<()> {
    if state.mfa_methods.get().passkey {
        return Ok(());
    }

    Err(off("this server no longer accepts new passkeys; set up an authenticator app instead"))
}

/// Refuses a step-up code where codes are off and the account has a passkey.
pub(super) async fn may_use_code(state: &SignIn, user: UserId) -> ApiResult<()> {
    if state.mfa_methods.codes_count_for(user).await? {
        return Ok(());
    }

    Err(off(
        "this server takes no codes from an account with a passkey: verify with your passkey (in a terminal: `forge auth step-up --browser`)",
    ))
}

/// Whether browsers offer passkeys on `origin`: HTTPS with a host name, or
/// `localhost`. An IP address cannot own a passkey.
fn offers_passkeys(origin: &str) -> bool {
    let Ok(u) = url::Url::parse(origin) else { return false };

    match u.host() {
        Some(url::Host::Domain("localhost")) => true,
        Some(url::Host::Domain(_)) => u.scheme() == "https",
        _ => false,
    }
}

/// `PUT /server/mfa/methods`.
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MfaMethodsRequest {
    /// People may set up an authenticator app.
    pub totp: bool,
    /// People may add a passkey.
    pub passkey: bool,
}

/// Sets both methods; applies at once. Codes can only be turned off from an
/// address where browsers offer passkeys, or nobody could set up a factor.
pub async fn put(
    State(state): State<AdminState>,
    caller: Caller,
    origin: RequestOrigin,
    Json(req): Json<MfaMethodsRequest>,
) -> ApiResult<Json<Methods>> {
    let methods = Methods { totp: req.totp, passkey: req.passkey };
    let platform = guard(&caller, AUDIT_UPDATE).await?;
    let current = &state.sign_in.mfa_methods;
    let from = current.get();

    if !methods.totp && !offers_passkeys(&origin.origin()) {
        let why = "passkeys need HTTPS and a host name: open Forge that way before turning authenticator apps off";
        caller.audit_denied(AUDIT_UPDATE, &platform, None, why).await;

        return Err(ApiError::conflict(why));
    }

    match current.set(methods, state.clock.now()).await {
        Ok(()) => {}
        Err(e @ MethodsError::NoneLeft) => return Err(ApiError::bad_request(e.to_string())),
        Err(MethodsError::Store(e)) => return Err(e.into()),
    }

    caller.audit(AUDIT_UPDATE, &platform, None, changed(&from, &methods)).await;

    Ok(Json(methods))
}

#[cfg(test)]
mod tests {
    use super::offers_passkeys;

    #[test]
    fn passkeys_need_https_and_a_host_name() {
        assert!(offers_passkeys("https://forge.example.com"));
        assert!(offers_passkeys("http://localhost:8080"));
        assert!(!offers_passkeys("http://forge.example.com"));
        assert!(!offers_passkeys("https://192.0.2.10"), "an address cannot own a passkey");
    }
}
