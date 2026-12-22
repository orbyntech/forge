//! Whether MFA-guarded actions need a verified second factor, as the
//! server applies it now (D-064, D-285).
//!
//! Two sources, in order: the runtime setting [`SETTING_KEY`] (a platform
//! administrator switches it in the console), else `[security] require_mfa`
//! in `forge.toml` or `FORGE_REQUIRE_MFA` (with the deprecated `dev_skip_mfa`
//! meaning off), which the server passes in as the configured value.
//!
//! The effective value is held in memory and read on every request, so a
//! change through [`MfaPolicy::set`] applies at once. `forge-server mfa
//! on|off` is the break-glass path: it edits `forge.toml` and clears the
//! stored setting, and applies at the next start.

use std::sync::{Arc, PoisonError, RwLock};

use forge_core::model::User;
use forge_core::passkey::PasskeyRepository;
use forge_core::ports::SettingsRepository;
use forge_core::{DomainError, DomainResult, Timestamp};
use serde::Serialize;
use serde_json::{Map, Value};

/// The instance setting that overrides the configured value. Under
/// `server.`, so the generic settings editor refuses it.
pub const SETTING_KEY: &str = "server.require_mfa";
/// Audit action of switching the setting.
pub const AUDIT_UPDATE: &str = "server.mfa_required.update";
/// Audit action of clearing it (`forge-server mfa on|off`).
pub const AUDIT_CLEAR: &str = "server.mfa_required.clear";

/// Where the effective value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MfaPolicySource {
    /// The runtime setting.
    Setting,
    /// `forge.toml` or the environment.
    Config,
}

/// The MFA policy as an administrator sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct MfaPolicyView {
    /// Whether MFA-guarded actions need a verified second factor now.
    pub required: bool,
    pub source: MfaPolicySource,
    /// The value from `forge.toml` or the environment.
    pub configured: bool,
    /// The runtime setting (`null` when not set).
    pub setting: Option<bool>,
}

/// Why a change was refused.
#[derive(Debug, thiserror::Error)]
pub enum MfaPolicyError {
    /// Turning it on would lock out the person who did it.
    #[error(
        "set up an authenticator app or a passkey on your own account first (Profile → Password & security), so requiring MFA does not lock you out"
    )]
    NoOwnFactor,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// The effective MFA policy. Cheap to clone: clones share the value.
#[derive(Debug, Clone)]
pub struct MfaPolicy {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    configured: bool,
    setting: RwLock<Option<bool>>,
    settings: Arc<dyn SettingsRepository>,
    passkeys: Arc<dyn PasskeyRepository>,
}

/// Parses a stored value; `None` when it is not `true` or `false`.
#[must_use]
pub fn parse_setting(v: &str) -> Option<bool> {
    match v.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

impl MfaPolicy {
    /// Reads the stored setting. A value that does not parse is ignored with
    /// a warning (the configured value applies).
    pub async fn load(
        settings: Arc<dyn SettingsRepository>,
        passkeys: Arc<dyn PasskeyRepository>,
        configured: bool,
    ) -> DomainResult<Self> {
        let stored = settings.get_setting(SETTING_KEY).await?;
        let setting = stored.as_deref().and_then(|v| {
            let parsed = parse_setting(v);

            if parsed.is_none() {
                tracing::warn!(key = SETTING_KEY, "ignoring the stored MFA setting: not true or false");
            }

            parsed
        });

        Ok(Self { inner: Arc::new(Inner { configured, setting: RwLock::new(setting), settings, passkeys }) })
    }

    fn setting(&self) -> Option<bool> {
        *self.inner.setting.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether MFA-guarded actions need a verified second factor now.
    #[must_use]
    pub fn required(&self) -> bool {
        self.setting().unwrap_or(self.inner.configured)
    }

    /// The effective value and where it comes from.
    #[must_use]
    pub fn view(&self) -> MfaPolicyView {
        let setting = self.setting();

        MfaPolicyView {
            required: setting.unwrap_or(self.inner.configured),
            source: if setting.is_some() { MfaPolicySource::Setting } else { MfaPolicySource::Config },
            configured: self.inner.configured,
            setting,
        }
    }

    /// Stores `required` and applies it. Turning it on is refused when `by`
    /// has no authenticator app and no passkey. Store first, then memory: a
    /// failed write leaves both unchanged.
    pub async fn set(&self, by: &User, required: bool, now: Timestamp) -> Result<MfaPolicyView, MfaPolicyError> {
        if required && !by.mfa_enabled() && self.inner.passkeys.list_passkeys(by.id).await?.is_empty() {
            return Err(MfaPolicyError::NoOwnFactor);
        }

        self.inner.settings.put_setting(SETTING_KEY, if required { "true" } else { "false" }, now).await?;
        *self.inner.setting.write().unwrap_or_else(PoisonError::into_inner) = Some(required);

        Ok(self.view())
    }

    /// Removes the stored setting, so the configured value applies; returns
    /// the setting that was removed.
    pub async fn clear(&self) -> DomainResult<Option<bool>> {
        let old = self.setting();
        self.inner.settings.delete_setting(SETTING_KEY).await?;
        *self.inner.setting.write().unwrap_or_else(PoisonError::into_inner) = None;

        Ok(old)
    }
}

/// A change of the effective value, for the audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MfaChange {
    pub from: bool,
    pub to: bool,
}

impl MfaChange {
    /// Audit details: `{from, to}`, and `via` for the CLI.
    #[must_use]
    pub fn audit_details(self, via: Option<&str>) -> Value {
        let mut m = Map::new();
        m.insert("from".into(), Value::Bool(self.from));
        m.insert("to".into(), Value::Bool(self.to));

        if let Some(v) = via {
            m.insert("via".into(), Value::from(v));
        }

        Value::Object(m)
    }
}

#[cfg(test)]
mod tests;
