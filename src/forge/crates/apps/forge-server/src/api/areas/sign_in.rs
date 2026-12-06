//! The sign-in area's state: password, TOTP, passkey and OIDC sign-in, the
//! signed-in user's own account, step-up and password reset.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_core::Clock;
use forge_core::allowed_hosts::AllowedHosts;
use forge_core::permissions::PermissionRepository;
use forge_core::ports::{Authorizer, SettingsRepository};
use forge_core::public_address::PublicAddress;
use forge_identity::IdentityService;
use forge_identity::oidc::{OidcProvider, PendingLogins};
use forge_identity::passkeys::PasskeyService;
use forge_store::Store;

use crate::api::remote_sessions::RemoteSessions;
use crate::captcha::Captchas;
use crate::challenge::LoginChallenges;
use crate::config::ServerConfig;
use crate::password_recovery::PasswordRecovery;
use crate::rate_limit::Windows;
use crate::state::AppState;
use crate::throttle::LoginThrottle;

/// What the sign-in handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct SignInState(Arc<SignIn>);

/// The sign-in area: its own throttles, challenges and factor services, and
/// the shared handles its handlers read.
#[derive(Debug)]
pub struct SignIn {
    pub config: ServerConfig,
    /// Store access ends when the area moves into `forge-identity` (S5).
    pub store: Store,
    /// Service accounts, which never sign in interactively (D-086).
    pub accounts: Arc<dyn PermissionRepository>,
    /// Server settings (the installer's initial password).
    pub settings: Arc<dyn SettingsRepository>,
    pub clock: Arc<dyn Clock>,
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
    /// The console address used in links people follow (D-120).
    pub public_address: PublicAddress,
    /// Hosts the console answers on (D-167).
    pub allowed_hosts: AllowedHosts,
    /// Browser terminal sessions, closed when a user's factors change.
    pub remote_sessions: RemoteSessions,
}

/// The handles the sign-in area shares with the rest of the server.
#[derive(Debug)]
pub struct SignInHandles {
    pub config: ServerConfig,
    pub store: Store,
    pub clock: Arc<dyn Clock>,
    pub audit: Arc<AuditLog>,
    pub authz: Arc<dyn Authorizer>,
    pub identity: IdentityService,
    pub passkeys: PasskeyService,
    pub oidc: Option<Arc<dyn OidcProvider>>,
    pub password_recovery: PasswordRecovery,
    pub public_address: PublicAddress,
    pub allowed_hosts: AllowedHosts,
    pub remote_sessions: RemoteSessions,
}

impl SignInState {
    /// Builds the area from its shared handles, with empty throttles,
    /// challenges and pending sign-ins.
    pub fn new(h: SignInHandles) -> Self {
        Self(Arc::new(SignIn {
            config: h.config,
            accounts: Arc::new(h.store.clone()),
            settings: Arc::new(h.store.clone()),
            store: h.store,
            clock: h.clock,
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
            public_address: h.public_address,
            allowed_hosts: h.allowed_hosts,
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

impl FromRef<AppState> for SignInState {
    fn from_ref(state: &AppState) -> Self {
        state.sign_in.clone()
    }
}
