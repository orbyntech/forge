//! The suffix every name in the fleet ends in: the runtime setting, else
//! the config file, else `local`.

use std::sync::Arc;

use forge_core::ports::SettingsRepository;
use forge_core::{DomainResult, Timestamp};
use serde::Serialize;

/// Settings key of the suffix set at runtime (`PUT /api/v1/names/suffix`).
pub const SUFFIX_KEY: &str = "names.suffix";

/// Where the suffix in use comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SuffixSource {
    /// The runtime setting (`names.suffix` in the settings store).
    Setting,
    /// `[names] suffix` in the config file (or `FORGE_NAMES_SUFFIX`).
    Config,
    /// Neither is set: `local`.
    Default,
}

/// Reads the suffix in use.
#[derive(Debug, Clone)]
pub struct NameSuffix {
    pub settings: Arc<dyn SettingsRepository>,
    /// `[names] suffix` from the config file (`local` when unset).
    pub configured: String,
}

impl NameSuffix {
    /// The suffix set at runtime, when there is a valid one. A store
    /// failure is an error, never "not set": falling back would rename the
    /// fleet.
    pub async fn stored(&self) -> DomainResult<Option<String>> {
        let all = self.settings.all_settings().await?;

        Ok(all
            .into_iter()
            .find(|(k, _)| k == SUFFIX_KEY)
            .map(|(_, v)| v)
            .filter(|v| forge_catalog::names::check_suffix(v).is_ok()))
    }

    /// The suffix in use and where it comes from: the runtime setting, else
    /// the config file, else `local`.
    pub async fn with_source(&self) -> DomainResult<(String, SuffixSource)> {
        if let Some(s) = self.stored().await? {
            return Ok((s, SuffixSource::Setting));
        }

        let c = &self.configured;
        let src = if c == forge_catalog::names::DEFAULT_SUFFIX { SuffixSource::Default } else { SuffixSource::Config };

        Ok((c.clone(), src))
    }

    /// The suffix in use.
    pub async fn get(&self) -> DomainResult<String> {
        Ok(self.with_source().await?.0)
    }

    /// Sets the runtime suffix (already checked); an empty one clears it,
    /// back to the config file's.
    pub async fn set(&self, suffix: &str, now: Timestamp) -> DomainResult<()> {
        if suffix.is_empty() {
            return self.settings.delete_setting(SUFFIX_KEY).await;
        }

        self.settings.put_setting(SUFFIX_KEY, suffix, now).await
    }
}
