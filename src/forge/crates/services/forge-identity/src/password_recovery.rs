//! Forgot-password by email (#57): a person who lost their password asks
//! for a single-use link on the sign-in page and sets a new password with it.
//!
//! * A request always gets the same answer and does its work in the
//!   background ([`PasswordRecovery::request`]), so neither the answer nor
//!   its timing tells whether the account exists.
//! * The link points at the server's own public address (never the address
//!   in the request, which the client controls) and carries the token in the
//!   URL fragment, which browsers do not send to the server, so it stays out
//!   of request logs. Only the token's hash is stored; it lives
//!   [`RESET_TTL`] and is used up by a reset or any password change.
//! * An account with a passkey verifies it as well, and one with an
//!   authenticator app gives a current code: access to the mailbox alone
//!   does not reset the password.
//! * A reset signs every session of the account out and sends a notice to
//!   its email address.
//!
//! Requests and resets are audited as [`AUDIT_RESET_REQUESTED`] and
//! [`AUDIT_RESET`], including refusals. The offline counterpart for an
//! administrator is `forge-server reset-password` (#56).

use std::sync::Arc;
use std::time::Duration;

use crate::{FactorProof, IdentityError, IdentityService};
use forge_core::mail::{DirectMail, MailAction, SendOutcome, accepted, mail_plain};
use forge_core::mail_brand::MailBrand;
use forge_core::model::{AuditEvent, AuditOutcome, User};
use forge_core::ports::AuditRecorder;
use forge_core::public_address::PublicAddress;
use forge_core::{DomainResult, EntityKind, EntityRef, UserId};
use serde_json::{Value, json};
use tokio::sync::broadcast;

use crate::system_email::{SendError, SystemEmail};

/// How long a reset link works.
pub const RESET_TTL: Duration = Duration::from_secs(30 * 60);
/// Audit action of a reset link request (sent or not).
pub const AUDIT_RESET_REQUESTED: &str = "auth.password.reset_requested";
/// Audit action of a password set without the current one: with a reset
/// link, or on the server host.
pub const AUDIT_RESET: &str = "auth.password.reset";
/// The console page a reset link opens.
pub const RESET_PAGE: &str = "/reset-password";

/// What the reset page shows before the new password is typed.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
pub struct ResetLinkInfo {
    /// The account's sign-in name.
    pub login: String,
    /// Whether a code from the authenticator app is needed too.
    pub mfa: bool,
    /// Whether the account's passkey is needed too (then no code is).
    pub passkey: bool,
}

/// Forgot-password requests and resets.
#[derive(Debug, Clone)]
pub struct PasswordRecovery {
    identity: IdentityService,
    email: SystemEmail,
    audit: Arc<dyn AuditRecorder>,
    public_address: PublicAddress,
    /// Ends live console connections of a user whose sessions were revoked.
    signed_out: broadcast::Sender<UserId>,
}

impl PasswordRecovery {
    /// The service over identity, the system email and the audit log.
    #[must_use]
    pub fn new(
        identity: IdentityService,
        email: SystemEmail,
        audit: Arc<dyn AuditRecorder>,
        public_address: PublicAddress,
        signed_out: broadcast::Sender<UserId>,
    ) -> Self {
        Self { identity, email, audit, public_address, signed_out }
    }

    /// Whether the sign-in page offers "Forgot password?": a system email
    /// server is set and the server knows its public address.
    pub async fn available(&self) -> DomainResult<bool> {
        Ok(!self.public_address.get().is_empty() && self.email.ready().await?)
    }

    /// Starts a reset for `login` in the background and returns at once.
    /// The caller answers the same way whatever happens next.
    pub fn request(&self, login: &str) {
        let this = self.clone();
        let login = login.trim().to_lowercase();

        tokio::spawn(async move { this.request_now(&login).await });
    }

    async fn request_now(&self, login: &str) {
        let actor = format!("login:{login}");
        let base = self.public_address.get();

        // Checked before a token is made: a link nobody can receive is not
        // stored.
        let ready = match self.email.ready().await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "password reset: could not read the system email settings");
                false
            }
        };

        if !ready || base.is_empty() {
            let reason = if ready { "the server has no public address" } else { "no system email server is set" };
            self.record(&actor, AUDIT_RESET_REQUESTED, None, AuditOutcome::Denied, json!({ "reason": reason })).await;

            return;
        }

        let (user, token) = match self.identity.issue_password_reset(login, RESET_TTL).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                let reason = "no account that can reset its password by email";
                self.record(&actor, AUDIT_RESET_REQUESTED, None, AuditOutcome::Denied, json!({ "reason": reason }))
                    .await;

                return;
            }
            Err(e) => {
                tracing::warn!(error = %e, "password reset: could not make a link");
                return;
            }
        };

        let link = format!("{base}{RESET_PAGE}#token={token}");
        let mail = reset_mail(&user, &base, &link, &self.email.brand());
        let outcome = self.send(&mail).await;
        let details = json!({ "sent": accepted(outcome), "result": outcome_text(outcome) });
        let result = if accepted(outcome) { AuditOutcome::Success } else { AuditOutcome::Failure };
        self.record(&actor, AUDIT_RESET_REQUESTED, Some(user.id), result, details).await;
    }

    /// The account a reset link is for and which factor it needs.
    pub async fn inspect(&self, token: &str) -> Result<ResetLinkInfo, IdentityError> {
        let user = self.identity.password_reset_user(token).await?;

        let passkey = self.identity.has_passkey(user.id).await?;

        Ok(ResetLinkInfo { login: user.login().to_owned(), mfa: user.mfa_enabled() && !passkey, passkey })
    }

    /// Audits that the reset with link `token` was refused.
    pub async fn refused(&self, token: &str, reason: &str) {
        let user = self.identity.password_reset_user(token).await.ok().map(|u| u.id);
        let actor = user.map_or_else(|| "anonymous".to_owned(), |u| format!("user:{u}"));
        self.record(&actor, AUDIT_RESET, user, AuditOutcome::Denied, json!({ "via": "email", "reason": reason })).await;
    }

    /// Sets the new password with a reset link (see
    /// [`IdentityService::complete_password_reset`]), signs the account out
    /// everywhere and emails a notice. Refusals are audited.
    pub async fn complete(&self, token: &str, new: &str, proof: FactorProof<'_>) -> Result<User, IdentityError> {
        let offered = matches!(proof, FactorProof::Passkey(_));

        let user = match self.identity.complete_password_reset(token, new, proof).await {
            Ok(u) => u,
            Err(e) => {
                // A missing factor is a step of the form, not a refusal;
                // another account's passkey is one.
                let step = matches!(e, IdentityError::MfaRequired | IdentityError::InvalidRequest(_))
                    || (matches!(e, IdentityError::PasskeyRequired) && !offered);

                if !step {
                    self.refused(token, &e.to_string()).await;
                }

                return Err(e);
            }
        };

        let _ = self.signed_out.send(user.id);
        let actor = format!("user:{}", user.id);
        self.record(&actor, AUDIT_RESET, Some(user.id), AuditOutcome::Success, json!({ "via": "email" })).await;

        let this = self.clone();
        let notice = changed_mail(&user, &self.public_address.get(), &self.email.brand());
        tokio::spawn(async move {
            let outcome = this.send(&notice).await;

            if !accepted(outcome) {
                tracing::warn!(result = outcome_text(outcome), "password reset: the change notice was not sent");
            }
        });

        Ok(user)
    }

    async fn send(&self, mail: &DirectMail) -> SendOutcome {
        match self.email.send(mail).await {
            Ok(o) => o,
            Err(SendError::NotConfigured) => SendOutcome::Failed(forge_core::notifications::FailureClass::Config),
            Err(SendError::Store(e)) => {
                tracing::warn!(error = %e, "password reset: could not read the system email settings");
                SendOutcome::Failed(forge_core::notifications::FailureClass::Config)
            }
        }
    }

    async fn record(&self, actor: &str, action: &str, user: Option<UserId>, outcome: AuditOutcome, details: Value) {
        let target = user.map_or_else(EntityRef::platform, |u| EntityRef::new(EntityKind::User, u));
        let ev = AuditEvent::new(actor, action, target, outcome).with_details(details);

        if let Err(e) = self.audit.record(ev).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }
}

/// How a send went, for the audit log: `smtp:<code>` or a failure class.
/// Never the server's text.
fn outcome_text(o: SendOutcome) -> String {
    match o {
        SendOutcome::Smtp(code) | SendOutcome::Status(code) => format!("smtp:{code}"),
        SendOutcome::Failed(class) => class.as_str().to_owned(),
    }
}

fn reset_mail(user: &User, base: &str, link: &str, brand: &MailBrand) -> DirectMail {
    let mins = RESET_TTL.as_secs() / 60;
    let body = format!(
        "Someone asked to reset the password of the {name} account {login} on {base}.\n\n\
         To choose a new password, open this link within {mins} minutes. It works once:\n\n\
         {link}\n\n\
         If you did not ask for this, ignore this email. Your password stays as it is.\n",
        name = mail_plain(&brand.name),
        login = mail_plain(user.login()),
        base = mail_plain(base),
    );

    DirectMail {
        to: user.email.clone().unwrap_or_default(),
        subject: format!("Reset your {} password", mail_plain(&brand.name)),
        body,
        action: Some(MailAction { label: "Choose a new password", url: link.to_owned() }),
    }
}

fn changed_mail(user: &User, base: &str, brand: &MailBrand) -> DirectMail {
    let body = format!(
        "The password of the {name} account {login} on {base} was just changed with a reset link, \
         and every session of the account was signed out.\n\n\
         If this was not you, contact your {short} administrator now.\n",
        name = mail_plain(&brand.name),
        short = mail_plain(brand.short()),
        login = mail_plain(user.login()),
        base = mail_plain(base),
    );

    DirectMail {
        to: user.email.clone().unwrap_or_default(),
        subject: format!("Your {} password was changed", mail_plain(&brand.name)),
        body,
        action: None,
    }
}

#[cfg(test)]
mod tests {
    use forge_core::{Timestamp, UserId};

    use super::*;

    fn user() -> User {
        User {
            id: UserId::new(),
            username: Some("ada".into()),
            email: Some("ada@example.com".into()),
            display_name: "Ada".into(),
            password_hash: None,
            totp_secret_sealed: None,
            oidc_subject: None,
            disabled: false,
            created_at: Timestamp(0),
        }
    }

    #[test]
    fn the_reset_mail_carries_the_link_and_the_lifetime() {
        let link = "https://forge.example.com/reset-password#token=abc";
        let m = reset_mail(&user(), "https://forge.example.com", link, &MailBrand::FORGE);
        assert_eq!(m.subject, "Reset your Orbyn Forge password");
        assert_eq!(m.action.as_ref().map(|a| a.url.as_str()), Some(link));
        assert_eq!(m.to, "ada@example.com");
        assert!(m.body.contains("https://forge.example.com/reset-password#token=abc"), "{}", m.body);
        assert!(m.body.contains("within 30 minutes"), "{}", m.body);
        assert!(m.body.contains("account ada on"), "{}", m.body);
        let n =
            changed_mail(&user(), "https://forge.example.com", &MailBrand { name: "Acme".into(), ..MailBrand::FORGE });
        assert_eq!(n.subject, "Your Acme password was changed");
        assert!(n.body.contains("your Acme administrator") && !n.body.contains("Forge"), "{}", n.body);
        assert!(!n.body.contains("token"), "{}", n.body);
        assert_eq!(outcome_text(SendOutcome::Smtp(250)), "smtp:250");
    }
}
