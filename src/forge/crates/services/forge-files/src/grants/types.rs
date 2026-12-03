//! Request, change and issue types for temporary SFTP grants.

use forge_core::files::FileGrant;
use serde::{Deserialize, Serialize};

/// What a user asks for when issuing access.
#[derive(Debug, Clone, Deserialize)]
pub struct NewGrant {
    pub name: String,
    pub roots: Vec<String>,
    #[serde(default)]
    pub write: bool,
    #[serde(default)]
    pub delete: bool,
    /// Lifetime in minutes (at most the configured maximum). Ignored with
    /// `never_expires`.
    #[serde(default)]
    pub expires_in_minutes: u32,
    /// No expiry: only when `[sftp] allow_never_expiry` is on, and only for
    /// callers with `file.admin`.
    #[serde(default)]
    pub never_expires: bool,
    #[serde(default)]
    pub allowed_ips: Vec<String>,
    #[serde(default = "one")]
    pub max_sessions: u32,
    #[serde(default)]
    pub bandwidth_kbps: Option<u32>,
    #[serde(default)]
    pub transfer_limit: Option<u64>,
}

fn one() -> u32 {
    1
}

/// Changes to a grant; absent fields stay as they are. `null` clears the
/// bandwidth and transfer limits.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantChanges {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub roots: Option<Vec<String>>,
    #[serde(default)]
    pub write: Option<bool>,
    #[serde(default)]
    pub delete: Option<bool>,
    /// New lifetime in minutes, counted from now.
    #[serde(default)]
    pub expires_in_minutes: Option<u32>,
    /// `true`: never expires (same rules as issuing).
    #[serde(default)]
    pub never_expires: Option<bool>,
    #[serde(default)]
    pub allowed_ips: Option<Vec<String>>,
    #[serde(default)]
    pub max_sessions: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    pub bandwidth_kbps: Option<Option<u32>>,
    #[serde(default, deserialize_with = "present")]
    pub transfer_limit: Option<Option<u64>>,
}

/// Tells a present `null` (`Some(None)`) from an absent field (`None`).
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// A newly issued grant and its token (shown once).
#[derive(Debug, Clone, Serialize)]
pub struct IssuedGrant {
    pub grant: FileGrant,
    pub token: String,
}
