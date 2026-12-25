//! The sign-in area's state: password, TOTP, passkey and OIDC sign-in, the
//! signed-in user's own account, step-up and password reset.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_core::Clock;
use forge_core::permissions::PermissionRepository;
use forge_core::ports::{ApiKeyRepository, Authorizer, RoleBindingRepository, SettingsRepository, UserRepository};
use forge_identity::IdentityService;
use forge_identity::oidc::{OidcProvider, PendingLogins};
use forge_identity::passkeys::PasskeyService;

use crate::config::ServerConfig;
use crate::public_address::AdminAddressSources;
use crate::rate_limit::Windows;
use crate::state::AppState;
use forge_identity::captcha::Captchas;
use forge_identity::challenge::LoginChallenges;
use forge_identity::mfa_methods::MfaMethods;
use forge_identity::mfa_policy::MfaPolicy;
use forge_identity::password_recovery::PasswordRecovery;
use forge_identity::throttle::LoginThrottle;
use forge_remote::remote_sessions::RemoteSessions;

/// What the sign-in handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct SignInState(Arc<SignIn>);

/// The sign-in area: its own throttles, challenges and factor services, and
/// the shared handles its handlers read, each through a port. It holds no
/// store (S5).
#[derive(Debug)]
pub struct SignIn {
    /// The server configuration (sign-in protection settings, proxies).
    pub config: ServerConfig,
    /// Time for challenge and session expiry.
    pub clock: Arc<dyn Clock>,
    /// People's accounts.
    pub users: Arc<dyn UserRepository>,
    /// API keys, ended with a person's removed passkeys.
    pub api_keys: Arc<dyn ApiKeyRepository>,
    /// Role bindings, shown on the signed-in person's own account.
    pub bindings: Arc<dyn RoleBindingRepository>,
    /// Where a platform administrator's sign-in address is recorded (D-167).
    pub admin_address: AdminAddressSources,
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
    /// Shared with the nodes area, whose revoke and remove codes count as
    /// step-up attempts.
    pub login_throttle: Arc<LoginThrottle>,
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
    /// Whether MFA-guarded actions need a verified second factor now: the
    /// one place every check reads it (D-285).
    pub mfa_policy: MfaPolicy,
    /// Which second factors people may set up (D-306).
    pub mfa_methods: MfaMethods,
}

/// The handles the sign-in area shares with the rest of the server.
#[derive(Debug)]
pub struct SignInHandles {
    pub config: ServerConfig,
    pub clock: Arc<dyn Clock>,
    pub users: Arc<dyn UserRepository>,
    pub api_keys: Arc<dyn ApiKeyRepository>,
    pub bindings: Arc<dyn RoleBindingRepository>,
    pub accounts: Arc<dyn PermissionRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub admin_address: AdminAddressSources,
    pub audit: Arc<AuditLog>,
    pub authz: Arc<dyn Authorizer>,
    pub identity: IdentityService,
    pub passkeys: PasskeyService,
    pub oidc: Option<Arc<dyn OidcProvider>>,
    pub password_recovery: PasswordRecovery,
    pub remote_sessions: RemoteSessions,
    pub mfa_policy: MfaPolicy,
    pub mfa_methods: MfaMethods,
}

impl SignInState {
    /// Builds the area from its shared handles, with empty throttles,
    /// challenges and pending sign-ins.
    pub fn new(h: SignInHandles) -> Self {
        Self(Arc::new(SignIn {
            config: h.config,
            clock: h.clock,
            users: h.users,
            api_keys: h.api_keys,
            bindings: h.bindings,
            admin_address: h.admin_address,
            accounts: h.accounts,
            settings: h.settings,
            audit: h.audit,
            authz: h.authz,
            identity: h.identity,
            passkeys: h.passkeys,
            oidc: h.oidc,
            oidc_pending: PendingLogins::default(),
            login_throttle: Arc::default(),
            login_challenges: LoginChallenges::default(),
            captchas: Captchas::default(),
            password_recovery: h.password_recovery,
            password_reset_requests: Windows::default(),
            remote_sessions: h.remote_sessions,
            mfa_policy: h.mfa_policy,
            mfa_methods: h.mfa_methods,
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
