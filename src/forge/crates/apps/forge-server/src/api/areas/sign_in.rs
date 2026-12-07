//! The sign-in area's state: password, TOTP, passkey and OIDC sign-in, the
//! signed-in user's own account, step-up and password reset.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_core::permissions::PermissionRepository;
use forge_core::ports::{Authorizer, SettingsRepository};
use forge_identity::IdentityService;
use forge_identity::oidc::{OidcProvider, PendingLogins};
use forge_identity::passkeys::PasskeyService;

use crate::api::remote_sessions::RemoteSessions;
use crate::captcha::Captchas;
use crate::challenge::LoginChallenges;
use crate::password_recovery::PasswordRecovery;
use crate::platform::Platform;
use crate::rate_limit::Windows;
use crate::state::AppState;
use crate::throttle::LoginThrottle;

/// What the sign-in handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct SignInState(Arc<SignIn>);

/// The sign-in area: its own throttles, challenges and factor services, and
/// the shared handles its handlers read. Dereferences to the shared
/// [`Platform`], whose store access ends when the area moves into
/// `forge-identity` (S5).
#[derive(Debug)]
pub struct SignIn {
    pub platform: Arc<Platform>,
    /// Service accounts, which never sign in interactively (D-086).
    pub accounts: Arc<dyn PermissionRepository>,
    /// Server settings (the installer's initial password).
    pub settings: Arc<dyn SettingsRepository>,
    pub audit: Arc<AuditLog>,
    pub authz: Arc<dyn Authorizer>,
    pub identity: IdentityService,
    /// Passkeys (WebAuthn) for sign-in and step-up.
    pub passkeys: PasskeyService,
    pub oidc: Option<Arc<dyn OidcProvider>>,
    pub oidc_pending: PendingLogins,
    pub login_throttle: LoginThrottle,
    /// Proof-of-work challenges for password sign-in (D-064).
    pub login_challenges: LoginChallenges,
    /// Image CAPTCHA after failed sign-ins (T01).
    pub captchas: Captchas,
    /// Forgot-password links by email (#57).
    pub password_recovery: PasswordRecovery,
    /// Forgot-password requests per sign-in name and per client address.
    pub password_reset_requests: Windows<String>,
    /// Browser terminal sessions, closed when a user's factors change.
    pub remote_sessions: RemoteSessions,
}

/// The handles the sign-in area shares with the rest of the server.
#[derive(Debug)]
pub struct SignInHandles {
    pub platform: Arc<Platform>,
    pub audit: Arc<AuditLog>,
    pub authz: Arc<dyn Authorizer>,
    pub identity: IdentityService,
    pub passkeys: PasskeyService,
    pub oidc: Option<Arc<dyn OidcProvider>>,
    pub password_recovery: PasswordRecovery,
    pub remote_sessions: RemoteSessions,
}

impl SignInState {
    /// Builds the area from its shared handles, with empty throttles,
    /// challenges and pending sign-ins.
    pub fn new(h: SignInHandles) -> Self {
        Self(Arc::new(SignIn {
            accounts: Arc::new(h.platform.store.clone()),
            settings: Arc::new(h.platform.store.clone()),
            platform: h.platform,
            audit: h.audit,
            authz: h.authz,
            identity: h.identity,
            passkeys: h.passkeys,
            oidc: h.oidc,
            oidc_pending: PendingLogins::default(),
            login_throttle: LoginThrottle::default(),
            login_challenges: LoginChallenges::default(),
            captchas: Captchas::default(),
            password_recovery: h.password_recovery,
            password_reset_requests: Windows::default(),
            remote_sessions: h.remote_sessions,
        }))
    }
}

impl Deref for SignInState {
    type Target = SignIn;

    fn deref(&self) -> &SignIn {
        &self.0
    }
}

impl Deref for SignIn {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for SignInState {
    fn from_ref(state: &AppState) -> Self {
        state.sign_in.clone()
    }
}
