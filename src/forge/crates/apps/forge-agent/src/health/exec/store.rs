//! The signed command checks the helper keeps, and looking one up.

use std::path::{Path, PathBuf};

use forge_catalog::apps::{AppSpec, Runtime, valid_slug};
use forge_catalog::health::{ApplySpec, Check, HealthPolicy, Purpose};
use serde::{Deserialize, Serialize};

use crate::updates::self_update::{HELPER_STATE, ensure_private_dir, read_nofollow, write_nofollow};

use super::*;

/// The command checks of one app as Forge signed them, kept by the helper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stored {
    pub(crate) environment: String,
    pub(crate) name: String,
    pub(crate) runtime: Runtime,
    pub(crate) revision: i64,
    /// When Forge issued the command (its clock): an older one is refused.
    pub(crate) issued_at_ms: i64,
    /// When the helper last received it (its clock): see [`MAX_POLICY_AGE`].
    pub(crate) stored_at_ms: i64,
    pub(crate) checks: Vec<StoredCheck>,
    /// The slot whose container exec checks run in (#73); empty for the
    /// single instance.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) slot: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoredCheck {
    pub(crate) purpose: Purpose,
    pub(crate) check: Check,
}

/// When a policy was issued and when it arrived, in epoch milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    pub issued_at_ms: i64,
    pub now_ms: i64,
}

impl Stored {
    pub(crate) fn new(
        environment: &str,
        name: &str,
        runtime: Runtime,
        revision: i64,
        policy: &HealthPolicy,
        at: Times,
    ) -> Self {
        let checks = policy
            .checks()
            .filter(|(_, c)| c.enabled && c.probe.runs_code())
            .map(|(purpose, c)| StoredCheck { purpose, check: c.clone() })
            .collect();
        Self {
            environment: environment.to_owned(),
            name: name.to_owned(),
            runtime,
            revision,
            issued_at_ms: at.issued_at_ms,
            stored_at_ms: at.now_ms,
            checks,
            slot: String::new(),
        }
    }
}

/// Where the helper keeps the signed command checks.
#[must_use]
pub fn state_dir() -> PathBuf {
    Path::new(HELPER_STATE).join("health")
}

pub(crate) fn file_of(dir: &Path, environment: &str, name: &str) -> PathBuf {
    // Slugs are `[a-z0-9-]` and never end in `-`, so `--` separates them.
    dir.join(format!("{environment}--{name}.json"))
}

pub(crate) fn load(dir: &Path, environment: &str, name: &str) -> Option<Stored> {
    let s: Stored = serde_json::from_slice(&read_nofollow(&file_of(dir, environment, name), MAX_STORED)?).ok()?;
    (s.environment == environment && s.name == name).then_some(s)
}

/// Writes the policy, unless the helper holds one Forge issued later. A
/// policy without command checks is written too: it is what remembers the
/// time of issue, so an older command with checks cannot come back.
pub(crate) fn save(dir: &Path, s: &Stored) -> Result<(), StoreError> {
    if !valid_slug(&s.environment, 40) || !valid_slug(&s.name, 40) {
        return Err(StoreError::InvalidName);
    }

    if load(dir, &s.environment, &s.name).is_some_and(|held| held.issued_at_ms > s.issued_at_ms) {
        return Err(StoreError::Older);
    }

    if let Some(parent) = dir.parent() {
        ensure_private_dir(parent).map_err(|e| StoreError::Io(e.into()))?;
    }

    ensure_private_dir(dir).map_err(|e| StoreError::Io(e.into()))?;
    let raw = serde_json::to_vec(s).map_err(|e| StoreError::Io(e.to_string()))?;

    write_nofollow(&file_of(dir, &s.environment, &s.name), &raw).map_err(|e| StoreError::Io(e.into()))
}

/// The signed app command `health`: replaces the command checks the helper
/// holds for the app. `spec` comes from a command the helper verified;
/// `at.issued_at_ms` is when Forge issued it.
pub fn store(dir: &Path, spec: &ApplySpec, at: Times) -> Result<Applied, StoreError> {
    if let Some(e) = spec.policy.validate().into_iter().next() {
        return Err(StoreError::InvalidPolicy { field: e.field, message: e.message });
    }

    let mut s = Stored::new(&spec.environment, &spec.name, spec.runtime, spec.revision, &spec.policy, at);
    s.slot.clone_from(&spec.slot);
    save(dir, &s)?;

    Ok(Applied { stored: true, revision: s.revision, command_checks: s.checks.len() })
}

/// Follows a signed deploy or removal: a deploy carries the app's policy
/// (revision 0, as the agent reports it until Forge sends the policy
/// again); a removal drops it. Best effort: it never fails the app action.
pub fn on_app_action(dir: &Path, action: &str, spec: &AppSpec, now_ms: i64) {
    // A slot (#73) gets its checks when traffic moves to it.
    if !spec.slot.is_empty() {
        return;
    }

    let r = match action {
        "deploy" => {
            let policy = spec.health.clone().unwrap_or_default();

            // A deploy is the newest word on the app: issued "now".
            let at = Times { issued_at_ms: now_ms, now_ms };
            save(dir, &Stored::new(&spec.environment, &spec.name, spec.runtime, 0, &policy, at))
        }
        "remove" => match std::fs::remove_file(file_of(dir, &spec.environment, &spec.name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::Io(e.to_string())),
            _ => Ok(()),
        },
        _ => return,
    };

    if let Err(e) = r {
        tracing::warn!(app = %spec.key(), error = %e, "could not update the stored command checks");
    }
}

/// The stored check `r` names, or why there is none.
pub fn lookup(dir: &Path, r: &CheckRef, now_ms: i64) -> Result<(Runtime, Check, String), Refusal> {
    r.validate().map_err(|_| Refusal::NoSuchCheck)?;
    let s = load(dir, &r.environment, &r.app).ok_or(Refusal::NoPolicy)?;
    if s.revision != r.revision {
        return Err(Refusal::StalePolicy);
    }

    let max_age = i64::try_from(MAX_POLICY_AGE.as_millis()).unwrap_or(i64::MAX);
    if now_ms.saturating_sub(s.stored_at_ms) > max_age {
        return Err(Refusal::PolicyExpired);
    }

    let found = s.checks.into_iter().find(|c| c.purpose == r.purpose && c.check.name == r.check);

    found.map(|c| (s.runtime, c.check, s.slot)).ok_or(Refusal::NoSuchCheck)
}
