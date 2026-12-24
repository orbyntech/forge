//! Password sign-in and the second factor it asks for.

use forge_core::model::User;
use forge_core::{DomainError, UserId};

use crate::service::{IdentityError, IdentityService, LoginOutcome, totp_aad};
use crate::{password, totp};

/// What someone gave as their second factor.
#[derive(Debug, Clone, Copy)]
pub enum FactorProof<'a> {
    None,
    /// A code from the authenticator app, not yet checked.
    Code(&'a str),
    /// The account whose passkey [`crate::passkeys::PasskeyService`] has
    /// just verified.
    Passkey(UserId),
}

impl IdentityService {
    /// Password login with a username or an email. An account with a passkey
    /// is refused with `PasskeyRequired`: it signs in with the passkey.
    /// Otherwise, with an authenticator app, `totp_code` is required.
    pub async fn login_password(
        &self,
        login: &str,
        pw: &str,
        totp_code: Option<&str>,
    ) -> Result<LoginOutcome, IdentityError> {
        let user = self.find_by_login(login).await?;

        let Some(user) = user else {
            // Spend the same time as a real verification.
            let _ = password::verify_blocking(pw, password::dummy_hash()).await;
            return Err(IdentityError::InvalidCredentials);
        };

        // An account without a password (single sign-on) spends the same
        // time, so timing does not tell it apart.
        let hash = user.password_hash.as_deref().unwrap_or_else(|| password::dummy_hash());
        let ok = password::verify_blocking(pw, hash).await && user.password_hash.is_some();
        if !ok {
            return Err(IdentityError::InvalidCredentials);
        }

        if user.disabled {
            return Err(IdentityError::Disabled);
        }

        let proof = totp_code.map_or(FactorProof::None, FactorProof::Code);
        let mfa = self.check_second_factor(&user, proof).await?;

        Ok(LoginOutcome::Authenticated { user, mfa })
    }

    /// Step-up check for destructive actions: verifies a fresh TOTP code of
    /// a user who has MFA enrolled.
    pub async fn verify_step_up(&self, user: &User, code: &str) -> Result<(), IdentityError> {
        self.check_totp(user, code).await
    }

    /// Asks for the second factor of `user`, if they have one, and says
    /// whether one was verified. A passkey comes before everything: once an
    /// account has one, no code replaces it (D-301).
    pub(crate) async fn check_second_factor(&self, user: &User, proof: FactorProof<'_>) -> Result<bool, IdentityError> {
        if self.has_passkey(user.id).await? {
            return match proof {
                FactorProof::Passkey(verified) if verified == user.id => Ok(true),
                _ => Err(IdentityError::PasskeyRequired),
            };
        }

        if !user.mfa_enabled() {
            return Ok(false);
        }

        let FactorProof::Code(code) = proof else { return Err(IdentityError::MfaRequired) };
        let code = code.trim();

        if code.is_empty() {
            return Err(IdentityError::MfaRequired);
        }

        self.check_totp(user, code).await?;

        Ok(true)
    }

    /// Whether `user` has registered a passkey.
    pub async fn has_passkey(&self, user: UserId) -> Result<bool, IdentityError> {
        Ok(!self.passkeys.list_passkeys(user).await?.is_empty())
    }

    async fn check_totp(&self, user: &User, code: &str) -> Result<(), IdentityError> {
        let sealed = user.totp_secret_sealed.as_deref().ok_or(IdentityError::InvalidMfa)?;
        let secret = self
            .envelope
            .open(sealed, &totp_aad(user.id))
            .map_err(|e| IdentityError::Store(DomainError::internal(e)))?;
        let step = totp::matched_step(&secret, code, self.clock.now().0 / 1000).ok_or(IdentityError::InvalidMfa)?;

        // Single use: a code (or an older one) that already enrolled, signed
        // in or stepped up is refused, so a seen code cannot be replayed. The
        // last step is stored, so a restart does not forget it (#40).
        if !self.users.claim_totp_step(user.id, step).await? {
            return Err(IdentityError::InvalidMfa);
        }

        Ok(())
    }
}
