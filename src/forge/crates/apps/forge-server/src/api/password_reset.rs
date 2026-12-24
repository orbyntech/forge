//! Forgot password (#57), for people who are not signed in. The work is in
//! [`forge_identity::password_recovery`]; these handlers check limits and answer.
//!
//! * `POST /api/v1/auth/password-reset` — asks for a reset link. Always
//!   `202` with the same body, whether or not the account exists.
//! * `POST /api/v1/auth/password-reset/check` — the account a link is for
//!   and which second factor it needs.
//! * `POST /api/v1/auth/password-reset/confirm` — sets the new password.
//!
//! The token travels in request bodies only, never in a URL the server sees.
//! The sign-in page offers the link when the `auth.password_reset`
//! capability is enabled.

use std::net::IpAddr;
use std::time::Duration;

use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use forge_identity::passkeys::AssertionResponse;
use forge_identity::{FactorProof, IdentityError};
use serde::{Deserialize, Serialize};

use crate::api::areas::{SignIn, SignInState};
use crate::error::{ApiError, ApiResult};
use forge_identity::password_recovery::ResetLinkInfo;

/// Requests per sign-in name per [`WINDOW`].
const PER_LOGIN: usize = 3;
/// Requests per client address per [`WINDOW`].
const PER_ADDRESS: usize = 10;
const WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResetRequest {
    /// Username or email.
    pub login: String,
    /// Login challenge (`GET /auth/challenge?login=`) and its solution,
    /// when the server asks for one.
    #[serde(default)]
    pub challenge_id: Option<String>,
    #[serde(default)]
    pub nonce: Option<String>,
}

/// The answer to every reset request.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ResetRequested {
    pub message: &'static str,
}

const REQUESTED: &str =
    "If this account can reset its password by email, a link is on its way. It works for 30 minutes.";

fn throttled() -> ApiError {
    ApiError::throttled("too many requests; try again in 15 minutes")
}

/// Whether one more request for `login` from `ip` is allowed. A loopback
/// peer is almost always an unconfigured reverse proxy that every client
/// shares, so it gets no address-wide limit (as for sign-in).
fn request_allowed(state: &SignIn, login: &str, ip: IpAddr) -> bool {
    let local = ip.is_loopback() || ip.to_canonical().is_loopback();
    let by_address = local
        || state.password_reset_requests.allow(
            &format!("ip:{}", forge_core::client_address::client_key(ip)),
            PER_ADDRESS,
            WINDOW,
        );

    by_address && state.password_reset_requests.allow(&format!("login:{login}"), PER_LOGIN, WINDOW)
}

/// `POST /auth/password-reset`.
pub async fn request(
    State(state): State<SignInState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<ResetRequest>,
) -> ApiResult<(StatusCode, Json<ResetRequested>)> {
    let login = req.login.trim().to_lowercase();

    if login.is_empty() || login.len() > 320 {
        return Err(ApiError::bad_request("login: a username or email"));
    }

    let ip = crate::client_addr::client_ip(&headers, peer, &state.config.trusted_proxies());
    super::session::check_challenge(&state, (req.challenge_id.as_deref(), req.nonce.as_deref()), &login, ip)?;

    if !request_allowed(&state, &login, ip) {
        return Err(throttled());
    }

    state.password_recovery.request(&login);

    Ok((StatusCode::ACCEPTED, Json(ResetRequested { message: REQUESTED })))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResetToken {
    /// The token from the reset link.
    pub token: String,
}

/// Wrong links and codes count against the client address.
fn confirm_key(ip: IpAddr) -> String {
    format!("password-reset:{}", forge_core::client_address::client_key(ip))
}

fn checked_token(state: &SignIn, token: &str, ip: IpAddr) -> ApiResult<()> {
    if !state.login_throttle.allowed(&confirm_key(ip)) {
        return Err(throttled());
    }

    if token.is_empty() || token.len() > 128 {
        state.login_throttle.record_failure(&confirm_key(ip));
        return Err(
            IdentityError::InvalidGrant("this reset link is not valid any more; ask for a new one".into()).into()
        );
    }

    Ok(())
}

/// Counts a refused link or code against the address.
fn refused(state: &SignIn, e: IdentityError, ip: IpAddr) -> ApiError {
    if matches!(e, IdentityError::InvalidGrant(_) | IdentityError::InvalidMfa) {
        state.login_throttle.record_failure(&confirm_key(ip));
    }

    e.into()
}

/// `POST /auth/password-reset/check`.
pub async fn check(
    State(state): State<SignInState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<ResetToken>,
) -> ApiResult<Json<ResetLinkInfo>> {
    let ip = crate::client_addr::client_ip(&headers, peer, &state.config.trusted_proxies());
    checked_token(&state, &req.token, ip)?;
    let info = state.password_recovery.inspect(&req.token).await.map_err(|e| refused(&state, e, ip))?;

    Ok(Json(info))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResetConfirm {
    /// The token from the reset link.
    pub token: String,
    pub new_password: String,
    /// A current code from the authenticator app, when the account has one.
    #[serde(default)]
    pub totp: Option<String>,
    /// The browser's answer to `POST /auth/passkey/begin`, when the account
    /// has a passkey.
    #[serde(default)]
    #[schemars(with = "Option<crate::api::schema_types::AssertionResponse>")]
    pub passkey: Option<AssertionResponse>,
}

/// `POST /auth/password-reset/confirm`: `204`, then sign in with the new
/// password. Every session of the account is signed out.
pub async fn confirm(
    State(state): State<SignInState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    origin: crate::request_origin::RequestOrigin,
    headers: HeaderMap,
    Json(req): Json<ResetConfirm>,
) -> ApiResult<StatusCode> {
    let ip = crate::client_addr::client_ip(&headers, peer, &state.config.trusted_proxies());
    checked_token(&state, &req.token, ip)?;

    let proof = match (&req.passkey, req.totp.as_deref()) {
        (Some(answer), _) => match super::passkeys::verified_account(&state, answer, &origin).await {
            Ok(user) => FactorProof::Passkey(user),
            Err(e) => {
                state.login_throttle.record_failure(&confirm_key(ip));
                state.password_recovery.refused(&req.token, "the passkey was not accepted").await;

                return Err(e);
            }
        },
        (None, Some(code)) => FactorProof::Code(code),
        (None, None) => FactorProof::None,
    };

    let user = state
        .password_recovery
        .complete(&req.token, &req.new_password, proof)
        .await
        .map_err(|e| refused(&state, e, ip))?;

    crate::bootstrap::forget_initial_password(state.settings.as_ref(), &state.config.data_dir, user.id).await;

    Ok(StatusCode::NO_CONTENT)
}
