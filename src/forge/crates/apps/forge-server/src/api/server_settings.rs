//! Server-level settings (D-120), shown in the console under **Settings**.
//!
//! * `GET /api/v1/server/settings` — the public address and the effective
//!   `forge.toml` values it falls back to.
//! * `PUT /api/v1/server/public-address` — sets the runtime public address.
//! * `DELETE /api/v1/server/public-address` — clears it (links use `public_url`).
//! * `PUT /api/v1/server/allowed-hosts` — sets the hosts the console answers
//!   on (D-167).
//! * `DELETE /api/v1/server/allowed-hosts` — back to `*` (any host).
//! * `PUT /api/v1/server/system-email` — sets the SMTP server Forge sends
//!   account mail through (#57).
//! * `DELETE /api/v1/server/system-email` — clears it (no account mail).
//! * `POST /api/v1/server/system-email/test` — sends a test message.
//! * `PUT`/`DELETE /api/v1/server/timezone` — see [`super::timezone`].
//! * `PUT /api/v1/server/mfa` — whether MFA-guarded actions need a verified
//!   second factor; overrides `[security] require_mfa` (D-285).
//!
//! Reading needs `view` on the platform (a platform-scope role). The writes
//! need `system.update` on the platform and an MFA-verified session (or MFA
//! turned off for the server).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_alerts::notify::SendOutcome;
use forge_alerts::notify::direct::accepted;
use forge_core::{Action, EntityRef};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::AdminState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_identity::mfa_methods::Methods;
use forge_identity::mfa_policy::{AUDIT_UPDATE as AUDIT_MFA_UPDATE, MfaPolicyError, MfaPolicyView};
use forge_identity::system_email::{
    AUDIT_CLEAR as AUDIT_SYSTEM_EMAIL_CLEAR, AUDIT_TEST as AUDIT_SYSTEM_EMAIL_TEST,
    AUDIT_UPDATE as AUDIT_SYSTEM_EMAIL_UPDATE, SendError, SystemEmailInput, SystemEmailView, TestSendError,
};
use forge_identity::timezone::TimezoneView;

/// Audit action of a public address change.
pub const AUDIT_PUBLIC_ADDRESS_UPDATE: &str = "server.public_address.update";
/// Audit action of clearing the public address.
pub const AUDIT_PUBLIC_ADDRESS_CLEAR: &str = "server.public_address.clear";
/// Audit action of an allowed-hosts change.
pub const AUDIT_ALLOWED_HOSTS_UPDATE: &str = "server.allowed_hosts.update";
/// Audit action of resetting the allowed hosts to `*`.
pub const AUDIT_ALLOWED_HOSTS_CLEAR: &str = "server.allowed_hosts.clear";

/// The refusal for anybody but a platform administrator.
const SYSTEM_EMAIL_ONLY: &str = "system email is for platform administrators";

/// Where the address links use comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressSource {
    /// The runtime setting.
    Setting,
    /// `public_url` in `forge.toml`.
    Config,
    /// Not pinned: the address an administrator last signed in on.
    LastAdmin,
    /// Not pinned and no administrator has signed in yet.
    None,
}

/// The public address and where it comes from.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct PublicAddressView {
    /// The address background links (alerts, OIDC) use now; empty when
    /// none is known yet. Links in the console use the address you are on.
    pub effective: String,
    pub source: AddressSource,
    /// The runtime setting (`null` when not set).
    pub setting: Option<String>,
    /// `public_url` from `forge.toml` (`null` when not set).
    pub configured: Option<String>,
    /// The address an administrator last signed in on (read-only,
    /// recorded automatically; used when nothing is pinned).
    pub last_admin: Option<String>,
    /// Whether links use HTTPS (from the effective address's scheme).
    pub https: bool,
    /// Browser origins the WebSocket and MCP Origin guards accept besides
    /// the request's own origin.
    pub allowed_origins: Vec<String>,
}

/// The hosts the console answers on.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct AllowedHostsView {
    /// Patterns: `*`, a host name or IP, or `*.example.com`.
    pub hosts: Vec<String>,
    /// Whether any host is allowed (`*` in the list).
    pub any: bool,
}

/// Read-only values from `forge.toml`.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ConfigView {
    pub public_url: Option<String>,
    pub node_public_url: String,
    pub agent_public_url: String,
    pub cookie_secure: bool,
    /// `[security] trusted_proxies`.
    pub trusted_proxies: Vec<String>,
}

/// `GET /api/v1/server/settings`.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ServerSettings {
    pub public_address: PublicAddressView,
    pub allowed_hosts: AllowedHostsView,
    /// The system email SMTP settings (#57); `null` unless you are a
    /// platform administrator.
    pub system_email: Option<SystemEmailView>,
    /// Whether MFA-guarded actions need a verified second factor, and where
    /// that comes from.
    pub mfa: MfaPolicyView,
    /// Which second factors people may set up (D-306).
    pub mfa_methods: Methods,
    /// The time zone emails show times in.
    pub timezone: TimezoneView,
    pub config: ConfigView,
}

/// Builds the public address view.
#[must_use]
pub fn address_view(state: &AdminState) -> PublicAddressView {
    let a = &state.public_address;
    let setting = a.runtime();
    let configured = Some(a.configured().to_owned()).filter(|c| !c.is_empty());
    let last_admin = a.last_admin();
    let effective = a.get();

    let source = match (&setting, &configured, &last_admin) {
        (Some(_), _, _) => AddressSource::Setting,
        (None, Some(_), _) => AddressSource::Config,
        (None, None, Some(_)) => AddressSource::LastAdmin,
        (None, None, None) => AddressSource::None,
    };

    PublicAddressView {
        https: effective.starts_with("https://"),
        source,
        allowed_origins: crate::public_address::allowed_origins(a),
        configured,
        last_admin,
        setting,
        effective,
    }
}

/// Builds the allowed-hosts view.
#[must_use]
pub fn hosts_view(state: &AdminState) -> AllowedHostsView {
    AllowedHostsView { hosts: state.allowed_hosts.list(), any: state.allowed_hosts.any() }
}

pub async fn get(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<ServerSettings>> {
    // Platform-scope readers only (not workspace roles); reading needs no MFA.
    caller.authorize(Action::View, EntityRef::platform()).await?;
    let c = &state.config;

    Ok(Json(ServerSettings {
        public_address: address_view(&state),
        allowed_hosts: hosts_view(&state),
        // SMTP settings are for platform administrators only.
        system_email: if is_platform_admin(&state, &caller).await? {
            Some(state.system_email.view().await?)
        } else {
            None
        },
        mfa: state.sign_in.mfa_policy.view(),
        mfa_methods: state.sign_in.mfa_methods.get(),
        timezone: state.timezone.view(state.clock.now()),
        config: ConfigView {
            public_url: c.public_url.clone(),
            node_public_url: c.node_forge_url().to_owned(),
            agent_public_url: c.agent_public_url.clone(),
            cookie_secure: c.cookie_secure,
            trusted_proxies: c.security.trusted_proxies.clone(),
        },
    }))
}

/// Whether the caller holds the platform administrator role on the platform.
pub(super) async fn is_platform_admin(state: &AdminState, caller: &Caller) -> ApiResult<bool> {
    use forge_core::ports::RoleBindingRepository;

    let bindings = state.store.list_bindings_for_user(caller.session.user.id).await?;

    Ok(bindings.iter().any(|b| b.role == forge_core::Role::PlatformAdmin && b.scope == EntityRef::platform()))
}

/// For writes only platform administrators may make: on top of
/// `system.update` (which a custom access profile could also grant), the
/// caller must hold the platform administrator role. `why` is the refusal.
pub(super) async fn admin_guard(state: &AdminState, caller: &Caller, action: &str, why: &str) -> ApiResult<EntityRef> {
    let platform = guard(caller, action).await?;

    if !is_platform_admin(state, caller).await? {
        caller.audit_denied(action, &platform, None, why).await;

        return Err(ApiError::forbidden(why));
    }

    Ok(platform)
}

/// The audit details of a changed setting: its value before and after.
pub(super) fn changed<T: Serialize, U: Serialize>(from: &T, to: &U) -> serde_json::Value {
    json!({ "from": from, "to": to })
}

/// What every write of a server setting needs.
pub(super) async fn guard(caller: &Caller, action: &str) -> ApiResult<EntityRef> {
    let platform = EntityRef::platform();
    caller.authorize(Action::SystemUpdate, platform.clone()).await?;
    caller.require_mfa(action, &platform).await?;

    Ok(platform)
}

pub async fn put_public_address(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<forge_api_types::server_setting::PublicAddressRequest>,
) -> ApiResult<Json<PublicAddressView>> {
    let platform = guard(&caller, AUDIT_PUBLIC_ADDRESS_UPDATE).await?;

    if let Err(e) = crate::public_address::validate(&req.value) {
        caller.audit_denied(AUDIT_PUBLIC_ADDRESS_UPDATE, &platform, None, &e.to_string()).await;
        return Err(ApiError::bad_request(format!("value: {e}")));
    }

    let from = state.public_address.get();
    crate::public_address::save(&state.store, &state.public_address, Some(&req.value), state.clock.now()).await?;
    let view = address_view(&state);
    caller.audit(AUDIT_PUBLIC_ADDRESS_UPDATE, &platform, None, changed(&from, &view.effective)).await;

    Ok(Json(view))
}

pub async fn delete_public_address(
    State(state): State<AdminState>,
    caller: Caller,
) -> ApiResult<Json<PublicAddressView>> {
    let platform = guard(&caller, AUDIT_PUBLIC_ADDRESS_CLEAR).await?;
    let from = state.public_address.get();
    crate::public_address::save(&state.store, &state.public_address, None, state.clock.now()).await?;
    let view = address_view(&state);
    caller.audit(AUDIT_PUBLIC_ADDRESS_CLEAR, &platform, None, changed(&from, &view.effective)).await;

    Ok(Json(view))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllowedHostsRequest {
    /// Patterns: `*`, `forge.example.com`, `192.0.2.1`, `*.example.com`.
    pub hosts: Vec<String>,
}

pub async fn put_allowed_hosts(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<AllowedHostsRequest>,
) -> ApiResult<Json<AllowedHostsView>> {
    let platform = guard(&caller, AUDIT_ALLOWED_HOSTS_UPDATE).await?;

    if let Err(e) = forge_core::allowed_hosts::parse_list(&req.hosts) {
        caller.audit_denied(AUDIT_ALLOWED_HOSTS_UPDATE, &platform, None, &e.to_string()).await;
        return Err(ApiError::bad_request(format!("hosts: {e}")));
    }

    let from = state.allowed_hosts.list();
    crate::allowed_hosts::save(&state.store, &state.allowed_hosts, Some(&req.hosts), state.clock.now()).await?;
    let view = hosts_view(&state);
    caller.audit(AUDIT_ALLOWED_HOSTS_UPDATE, &platform, None, changed(&from, &view.hosts)).await;

    Ok(Json(view))
}

pub async fn delete_allowed_hosts(
    State(state): State<AdminState>,
    caller: Caller,
) -> ApiResult<Json<AllowedHostsView>> {
    let platform = guard(&caller, AUDIT_ALLOWED_HOSTS_CLEAR).await?;
    let from = state.allowed_hosts.list();
    crate::allowed_hosts::save(&state.store, &state.allowed_hosts, None, state.clock.now()).await?;
    let view = hosts_view(&state);
    caller.audit(AUDIT_ALLOWED_HOSTS_CLEAR, &platform, None, changed(&from, &view.hosts)).await;

    Ok(Json(view))
}

/// `PUT /server/mfa`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MfaPolicyRequest {
    /// Whether MFA-guarded actions need a verified second factor.
    pub required: bool,
}

/// Switches the MFA policy at once, for every session. Turning it on is
/// refused while the caller has no factor of their own (no lock-out).
pub async fn put_mfa(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<MfaPolicyRequest>,
) -> ApiResult<Json<MfaPolicyView>> {
    let platform = guard(&caller, AUDIT_MFA_UPDATE).await?;
    let policy = &state.sign_in.mfa_policy;
    let from = policy.required();

    let view = match policy.set(&caller.session.user, req.required, state.clock.now()).await {
        Ok(v) => v,
        Err(MfaPolicyError::NoOwnFactor) => {
            let e = MfaPolicyError::NoOwnFactor.to_string();
            caller.audit_denied(AUDIT_MFA_UPDATE, &platform, None, &e).await;

            return Err(ApiError::new(StatusCode::CONFLICT, crate::error_codes::MFA_NOT_ENROLLED, e));
        }
        Err(MfaPolicyError::Store(e)) => return Err(e.into()),
    };

    let details = forge_identity::mfa_policy::MfaChange { from, to: view.required }.audit_details(None);
    caller.audit(AUDIT_MFA_UPDATE, &platform, None, details).await;

    Ok(Json(view))
}

/// `PUT /server/system-email`: the SMTP settings, as
/// [`SystemEmailInput`] (declared here so the OpenAPI document types it).
// `Debug` of the input hides the password.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct SystemEmailRequest(pub SystemEmailInput);

pub async fn put_system_email(
    State(state): State<AdminState>,
    caller: Caller,
    Json(SystemEmailRequest(req)): Json<SystemEmailRequest>,
) -> ApiResult<Json<SystemEmailView>> {
    let platform = admin_guard(&state, &caller, AUDIT_SYSTEM_EMAIL_UPDATE, SYSTEM_EMAIL_ONLY).await?;
    let from = state.system_email.view().await?.smtp_host;

    if let Err(e) = state.system_email.set(&req, state.clock.now()).await {
        caller.audit_denied(AUDIT_SYSTEM_EMAIL_UPDATE, &platform, None, &e.to_string()).await;
        return Err(e.into());
    }

    let view = state.system_email.view().await?;
    let details = json!({
        "smtp_host": { "from": from, "to": view.smtp_host },
        "smtp_port": view.smtp_port,
        "tls": view.tls,
        "username_set": view.username.is_some(),
        "password_changed": req.password.is_some(),
    });
    caller.audit(AUDIT_SYSTEM_EMAIL_UPDATE, &platform, None, details).await;

    Ok(Json(view))
}

pub async fn delete_system_email(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<SystemEmailView>> {
    let platform = admin_guard(&state, &caller, AUDIT_SYSTEM_EMAIL_CLEAR, SYSTEM_EMAIL_ONLY).await?;
    let from = state.system_email.view().await?.smtp_host;
    state.system_email.clear().await?;
    let view = state.system_email.view().await?;
    caller.audit(AUDIT_SYSTEM_EMAIL_CLEAR, &platform, None, json!({ "smtp_host": from })).await;

    Ok(Json(view))
}

/// The result of a test message.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SystemEmailTestResult {
    /// Whether the SMTP server accepted the message.
    pub sent: bool,
    pub to: String,
    /// The SMTP server's last reply code, when it answered.
    pub smtp_reply: Option<u16>,
    /// Why it was not sent (`timeout`, `connect`, `tls`, `blocked_target`,
    /// `secret`, `config`, `smtp_reply`).
    pub error: Option<&'static str>,
}

impl SystemEmailTestResult {
    fn new(to: String, outcome: SendOutcome) -> Self {
        Self {
            sent: accepted(outcome),
            to,
            smtp_reply: match outcome {
                SendOutcome::Smtp(c) => Some(c),
                _ => None,
            },
            error: match outcome {
                SendOutcome::Failed(c) => Some(c.as_str()),
                SendOutcome::Smtp(c) if !(200..300).contains(&c) => Some("smtp_reply"),
                _ => None,
            },
        }
    }
}

pub async fn test_system_email(
    State(state): State<AdminState>,
    caller: Caller,
    body: Option<Json<forge_api_types::server_setting::SystemEmailTest>>,
) -> ApiResult<Json<SystemEmailTestResult>> {
    let platform = admin_guard(&state, &caller, AUDIT_SYSTEM_EMAIL_TEST, SYSTEM_EMAIL_ONLY).await?;
    let req = body.map(|Json(b)| b).unwrap_or_default();
    let to = req.to.or_else(|| caller.session.user.email.clone()).map(|t| t.trim().to_owned()).unwrap_or_default();

    if to.is_empty() {
        return Err(ApiError::bad_request("to: your account has no email address; name one"));
    }

    let allow = |key: &str, limit, window| state.sign_in.password_reset_requests.allow(&key.to_owned(), limit, window);
    let server = state.public_address.get();

    let now = state.clock.now();
    let times = &state.timezone;

    let outcome = match state.system_email.send_test(caller.session.user.id, &to, &server, now, times, allow).await {
        Ok(o) => o,
        Err(TestSendError::Throttled { report }) => {
            // Once per person and window: refusals cannot flood the log.
            if report {
                caller.audit_denied(AUDIT_SYSTEM_EMAIL_TEST, &platform, None, "too many test messages").await;
            }

            return Err(ApiError::throttled("too many test messages; wait a minute"));
        }
        Err(TestSendError::Send(SendError::NotConfigured)) => {
            caller.audit_denied(AUDIT_SYSTEM_EMAIL_TEST, &platform, None, "no system email server is set").await;
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                crate::error_codes::NOT_CONFIGURED,
                "set up the system email SMTP server first",
            ));
        }
        Err(TestSendError::Send(SendError::Store(e))) => return Err(e.into()),
    };

    let result = SystemEmailTestResult::new(to, outcome);
    let details = json!({ "sent": result.sent, "smtp_reply": result.smtp_reply, "error": result.error });
    caller.audit(AUDIT_SYSTEM_EMAIL_TEST, &platform, None, details).await;

    Ok(Json(result))
}
