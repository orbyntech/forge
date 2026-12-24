//! Which second factors people may set up on this server (D-306).
//!
//! Turning a method off never locks anyone out and never weakens an account:
//! nobody can set it up from then on, and a factor that exists keeps working.
//! One thing ends at once: where codes are off, an account that also has a
//! passkey steps up with the passkey only. An account whose only factor is
//! an authenticator app keeps using it until its owner adds a passkey.
//!
//! The value is held in memory and read on every request, like
//! [`crate::mfa_policy::MfaPolicy`].

use std::sync::{Arc, PoisonError, RwLock};

use forge_core::passkey::PasskeyRepository;
use forge_core::ports::SettingsRepository;
use forge_core::{DomainError, DomainResult, Timestamp, UserId};
use serde::{Deserialize, Serialize};

/// The instance setting. Under `server.`, so the generic settings editor
/// refuses it.
pub const SETTING_KEY: &str = "server.mfa_methods";
/// Audit action of changing it.
pub const AUDIT_UPDATE: &str = "server.mfa_methods.update";

/// The methods people may set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Methods {
    /// Codes from an authenticator app.
    pub totp: bool,
    pub passkey: bool,
}

impl Default for Methods {
    fn default() -> Self {
        Self { totp: true, passkey: true }
    }
}

/// Why a change was refused.
#[derive(Debug, thiserror::Error)]
pub enum MethodsError {
    #[error("leave at least one method on, so people can set up a second factor")]
    NoneLeft,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// The effective methods. Cheap to clone: clones share the value.
#[derive(Debug, Clone)]
pub struct MfaMethods {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    value: RwLock<Methods>,
    settings: Arc<dyn SettingsRepository>,
    passkeys: Arc<dyn PasskeyRepository>,
}

impl MfaMethods {
    /// Reads the stored setting. One that does not parse is ignored with a
    /// warning: both methods are on.
    pub async fn load(
        settings: Arc<dyn SettingsRepository>,
        passkeys: Arc<dyn PasskeyRepository>,
    ) -> DomainResult<Self> {
        let value = match settings.get_setting(SETTING_KEY).await? {
            Some(v) => serde_json::from_str(&v).unwrap_or_else(|e| {
                tracing::warn!(key = SETTING_KEY, error = %e, "ignoring the stored MFA methods");
                Methods::default()
            }),
            None => Methods::default(),
        };

        Ok(Self { inner: Arc::new(Inner { value: RwLock::new(value), settings, passkeys }) })
    }

    #[must_use]
    pub fn get(&self) -> Methods {
        *self.inner.value.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stores `methods` and applies them. Store first, then memory: a failed
    /// write leaves both unchanged.
    pub async fn set(&self, methods: Methods, now: Timestamp) -> Result<(), MethodsError> {
        if !methods.totp && !methods.passkey {
            return Err(MethodsError::NoneLeft);
        }

        let v = serde_json::to_string(&methods).map_err(DomainError::internal)?;
        self.inner.settings.put_setting(SETTING_KEY, &v, now).await?;
        *self.inner.value.write().unwrap_or_else(PoisonError::into_inner) = methods;

        Ok(())
    }

    /// Whether a code verifies `user` in an open session: always while codes
    /// are on, otherwise only while they have no passkey to use instead.
    pub async fn codes_count_for(&self, user: UserId) -> DomainResult<bool> {
        Ok(self.get().totp || self.inner.passkeys.list_passkeys(user).await?.is_empty())
    }
}

#[cfg(test)]
mod tests;
