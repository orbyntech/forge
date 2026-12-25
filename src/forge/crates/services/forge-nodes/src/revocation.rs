//! Revoking, removing and renaming a node, and the confirmation a revoke or
//! remove needs. The handler authorizes first, audits each refusal the
//! confirmation reports, and audits the outcome.

use std::sync::Arc;

use forge_core::model::{AgentStatus, NodeRole, Server, User};
use forge_core::permissions::PermissionRepository;
use forge_core::ports::{EnrollmentRepository, ServerRepository};
use forge_core::{Clock, DomainError, ServerId};
use forge_identity::IdentityService;
use forge_identity::throttle::{LoginThrottle, StepUpCode};

use crate::error::{NodesError, NodesResult};

/// Who confirms a revoke or remove, and what they typed.
#[derive(Debug, Clone, Copy)]
pub struct Confirmation<'a> {
    /// The person (or service account) asking.
    pub user: &'a User,
    /// Whether the session already verified a second factor.
    pub session_mfa: bool,
    /// The hostname typed to confirm.
    pub confirm_hostname: &'a str,
    /// The authenticator code, when one was given.
    pub totp_code: Option<&'a str>,
}

/// A refused confirmation: the error to answer with, and the reason to
/// audit as a denial (none when the refusal must not be audited again).
#[derive(Debug)]
pub struct Refused {
    pub audit: Option<&'static str>,
    pub error: NodesError,
}

impl Refused {
    fn new(audit: Option<&'static str>, error: NodesError) -> Self {
        Self { audit, error }
    }
}

/// A rename: the node before it, and its new console name (none shows the
/// hostname).
#[derive(Debug, Clone)]
pub struct Renamed {
    pub before: Server,
    pub to: Option<String>,
}

/// The revoke, remove and rename use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Revocation {
    pub servers: Arc<dyn ServerRepository>,
    pub enrollment: Arc<dyn EnrollmentRepository>,
    /// Service accounts, which need an elevated token instead of a code.
    pub accounts: Arc<dyn PermissionRepository>,
    /// Checks authenticator codes.
    pub identity: IdentityService,
    /// Sign-in's throttle: an inline code counts as a step-up attempt.
    pub throttle: Arc<LoginThrottle>,
    /// Whether the server requires MFA, read at each confirmation.
    pub mfa_policy: forge_identity::mfa_policy::MfaPolicy,
    /// Whether a person's codes still count (D-306).
    pub mfa_methods: forge_identity::mfa_methods::MfaMethods,
    pub clock: Arc<dyn Clock>,
}

impl Revocation {
    /// Checks a revoke or remove confirmation: the exact hostname, an
    /// authenticator code when MFA is required and the person has one, an
    /// elevated token when the caller is a service account, and, when MFA
    /// is required, an authenticator (or a session that verified a passkey)
    /// for a person who has none.
    pub async fn confirm(&self, server: &Server, c: Confirmation<'_>) -> Result<(), Refused> {
        let user = c.user;

        if c.confirm_hostname.trim() != server.hostname {
            return Err(Refused::new(
                Some("hostname confirmation mismatch"),
                NodesError::bad_request("type the node's hostname exactly to confirm"),
            ));
        }

        let codes = user.mfa_enabled()
            && self.mfa_methods.codes_count_for(user.id).await.map_err(|e| Refused::new(None, e.into()))?;

        if codes && self.mfa_policy.required() {
            let code = c.totp_code.map(str::trim).unwrap_or_default();

            // Same throttle as step-up: an inline code is no side door for guessing.
            let verify = async { !code.is_empty() && self.identity.verify_step_up(user, code).await.is_ok() };

            match self.throttle.step_up_code(user.id, self.clock.now(), verify).await {
                StepUpCode::Verified => {}
                StepUpCode::Throttled { report } => {
                    // Once per person and window: refusals cannot flood the log.
                    let audit = report.then_some("too many wrong codes");

                    return Err(Refused::new(
                        audit,
                        NodesError::Throttled("too many attempts; try again in 15 minutes".into()),
                    ));
                }
                StepUpCode::Wrong => {
                    return Err(Refused::new(
                        Some("invalid MFA code"),
                        DomainError::Denied("a valid authenticator code is required to revoke or remove a node".into())
                            .into(),
                    ));
                }
            }
        }

        // A service account has no authenticator, so nothing above asks it for
        // a second factor. Where MFA is required, its token must be elevated, as
        // for the actions behind the MFA guardrail (D-097).
        if !c.session_mfa && self.is_service_account(user).await? {
            return Err(Refused::new(
                Some("an elevated token is required"),
                DomainError::StepUpRequired(
                    "a service account needs an elevated token to revoke or remove a node".into(),
                )
                .into(),
            ));
        }

        // A person with no authenticator, or whose codes no longer count, has
        // no code to give. Where MFA is required they are refused, as by the
        // other MFA-guarded actions, unless the session already verified a
        // factor (a passkey).
        if self.mfa_policy.required() && !codes && !c.session_mfa {
            let how = if user.mfa_enabled() {
                "verify it's you with your passkey before revoking or removing a node"
            } else {
                "set up an authenticator app in Profile → Password & security (/profile/security) before revoking or removing a node"
            };

            return Err(Refused::new(
                Some("an authenticator is required"),
                DomainError::StepUpRequired(how.into()).into(),
            ));
        }

        Ok(())
    }

    /// Whether `user` is a service account; a failed read is refused
    /// without a denial audit.
    async fn is_service_account(&self, user: &User) -> Result<bool, Refused> {
        match self.accounts.get_service_account(user.id).await {
            Ok(a) => Ok(a.is_some()),
            Err(e) => Err(Refused::new(None, e.into())),
        }
    }

    /// Revokes node `server`'s certificate and marks it revoked.
    pub async fn revoke(&self, server: &Server) -> NodesResult<()> {
        if let Some(serial) = &server.cert_serial {
            self.enrollment
                .revoke_certificate(&forge_pki::canonical_serial(serial), server.id, self.clock.now())
                .await?;
        }

        self.servers.set_status(server.id, AgentStatus::Revoked).await?;

        Ok(())
    }

    /// Refuses to remove the control node.
    pub fn check_removable(server: &Server) -> NodesResult<()> {
        if server.role == NodeRole::Control {
            return Err(DomainError::Conflict("the control node cannot be removed".into()).into());
        }

        Ok(())
    }

    /// Removes node `server` for good: its certificate is revoked, then the
    /// node and everything recorded for it are deleted (see
    /// `ServerRepository::delete_server`).
    ///
    /// Not atomic, in a safe order: revoked first, so the serial stays on
    /// the revocation list after the node row is gone and the old
    /// certificate can never reconnect; a retry deletes what is left.
    pub async fn remove(&self, server: &Server) -> NodesResult<()> {
        let now = self.clock.now();

        if let Some(serial) = &server.cert_serial {
            self.enrollment.revoke_certificate(&forge_pki::canonical_serial(serial), server.id, now).await?;
        }

        self.servers.delete_server(server.id, now).await?;

        Ok(())
    }

    /// Renames node `id` in the console; the machine's hostname is
    /// untouched, and a name equal to it (or empty) clears the console name.
    pub async fn rename(&self, id: ServerId, name: &str) -> NodesResult<Renamed> {
        let before = self.servers.get_server(id).await?;
        let name = name.trim();

        if name.chars().count() > 63 || name.chars().any(char::is_control) {
            return Err(NodesError::bad_request("node names are at most 63 characters, without control characters"));
        }

        let to = (!name.is_empty() && name != before.hostname).then(|| name.to_owned());
        self.servers.rename_server(id, to.as_deref()).await?;

        Ok(Renamed { before, to })
    }
}
