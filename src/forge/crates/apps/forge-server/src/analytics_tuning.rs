//! Analytics settings changed at runtime (D-136): retention, the managed
//! engine's CPU and memory, log search limits, the ingest queue and disk
//! protection.
//!
//! The settings themselves (names, bounds, validation) are the contract in
//! `forge_analytics_proto::tuning`, shared with the analytics worker that
//! applies them (D-141). This module reads the administrators' overrides,
//! stored in the operational database (settings key [`OVERRIDES_KEY`]);
//! the `forge.toml` defaults come from `AnalyticsSettings::tuning`.

pub use forge_analytics_proto::tuning::{
    Group, Invalid, Overrides, Patch, Setting, Tuning, shortened_retention, validate,
};

/// Settings key holding the overrides as JSON.
pub const OVERRIDES_KEY: &str = "analytics.overrides";

/// Settings that no longer exist, dropped from stored overrides so the
/// others still load: `memory_limit_mb` (the cgroup memory limit, D-140).
const REMOVED: &[&str] = &["memory_limit_mb"];

/// Why stored overrides could not be read.
#[derive(Debug, thiserror::Error)]
enum StoredError {
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Invalid(#[from] Invalid),
}

fn parse_stored(raw: &str) -> Result<Overrides, StoredError> {
    let mut v: serde_json::Value = serde_json::from_str(raw)?;
    if let Some(m) = v.as_object_mut() {
        for k in REMOVED {
            if m.remove(*k).is_some() {
                tracing::info!(setting = k, "ignoring a stored analytics setting that no longer exists");
            }
        }
    }

    let o: Overrides = serde_json::from_value(v)?;
    validate(&o)?;

    Ok(o)
}

/// Reads the stored overrides. A value that no longer parses or validates
/// is ignored with a warning: the defaults from `forge.toml` are safe, and
/// a bad row must not stop the server from starting.
pub async fn load(settings: &dyn forge_core::ports::SettingsRepository) -> anyhow::Result<Overrides> {
    let stored = settings.all_settings().await?.into_iter().find(|(k, _)| k == OVERRIDES_KEY).map(|(_, v)| v);
    let Some(raw) = stored else { return Ok(Overrides::default()) };
    match parse_stored(&raw) {
        Ok(o) => Ok(o),
        Err(e) => {
            tracing::warn!(error = %e, "stored analytics settings are invalid; using forge.toml");
            Ok(Overrides::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_settings_in_stored_overrides_are_dropped() {
        let o = parse_stored(r#"{"memory_limit_mb": 512, "app_logs_days": 9}"#).unwrap();
        assert_eq!(o, Overrides { app_logs_days: Some(9), ..Overrides::default() });
        assert!(parse_stored(r#"{"app_logs_days": 0}"#).is_err(), "out of bounds");
    }
}
