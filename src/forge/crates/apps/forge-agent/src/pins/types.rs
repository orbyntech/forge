//! The pin set's limits, file names, error and stored shape.

use forge_proto::messages::ServerKeys;
use serde::{Deserialize, Serialize};

/// Most keys in a pin set.
pub const MAX_PINS: usize = 8;
/// Largest pin file read.
pub const MAX_FILE: u64 = 64 * 1024;
/// The root-owned folder of the pin file on Linux nodes.
pub const SYSTEM_DIR: &str = "/var/lib/forge-agent-pins";
/// The pin file's name.
pub const FILE: &str = "pins.toml";
/// How long a key Forge stopped announcing stays pinned (30 days).
pub const RETIRED_KEPT: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 3600);
/// Label of keys added by an operator.
pub const LABEL_MANUAL: &str = "manual";
/// Most revoked fingerprints remembered.
pub const MAX_REVOKED: usize = 32;
/// The lock file writers of the pin file hold (next to it).
pub const LOCK_FILE: &str = "pins.lock";
/// Label of the key from the enrollment token.
pub const LABEL_ENROLLMENT: &str = "enrollment";
/// The pin set of an enrollment run as the agent user, staged in the state
/// directory until the root helper adopts it ([`adopt_staged`]).
pub const STAGED_FILE: &str = "pins.enrolled.toml";

/// What can go wrong with the pin set.
#[derive(Debug, thiserror::Error)]
pub enum PinError {
    #[error("not a key fingerprint: {0} (expected 64 hex digits, optionally prefixed sha256:)")]
    Fingerprint(String),
    #[error("the pin set is full ({MAX_PINS} keys); remove one first with 'forge-agent pins remove'")]
    Full,
    #[error("{0}: {1}")]
    Io(String, String),
    #[error("{0} is unreadable: {1}")]
    Parse(String, String),
    #[error("the key announcement was refused: {0}")]
    Announcement(String),
    #[error("key announcement {got} is older than the one applied ({applied}); ignored")]
    Stale { got: u64, applied: u64 },
    #[error("key announcement {0} names other keys than the one applied with the same sequence; ignored")]
    Replayed(u64),
    #[error("{0} was revoked by Forge; add it anyway with --force")]
    Revoked(String),
}

/// One pinned key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// SHA-256 of the key's SubjectPublicKeyInfo, 64 lower-case hex digits.
    pub sha256: String,
    /// `current`, `next`, `enrollment` or `manual` (or an operator's own).
    pub label: String,
    /// When it was added (ms since epoch).
    pub added_ms: i64,
    /// When Forge stopped announcing it; dropped [`RETIRED_KEPT`] later.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_ms: Option<i64>,
}

/// The pin file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinSet {
    /// Sequence of the last applied announcement (0: none, or an older
    /// server).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sequence: u64,
    /// Digest of that announcement's keys and revocations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announcement_digest: Option<String>,
    /// Fingerprints Forge revoked; never pinned again by an announcement.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revoked: Vec<String>,
    #[serde(default)]
    pub server_keys: Vec<Pin>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if signature")]
const fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// What an announcement says, independent of when it was signed.
pub(super) fn announcement_digest(keys: &ServerKeys) -> String {
    let mut k: Vec<String> =
        keys.keys.iter().map(|k| format!("{}:{}", k.sha256.to_ascii_lowercase(), k.label)).collect();
    k.sort();
    let mut r: Vec<String> = keys.revoked.iter().map(|f| f.to_ascii_lowercase()).collect();
    r.sort();

    forge_secrets::crypto::sha256_hex(format!("{}|{}", k.join(","), r.join(",")).as_bytes())
}

pub(super) fn canonical(fp: &str) -> Result<String, PinError> {
    forge_pki::parse_fingerprint(fp).ok_or_else(|| PinError::Fingerprint(fp.chars().take(80).collect()))
}

pub(super) fn clean_label(label: &str) -> String {
    let l: String = label.chars().filter(|c| !c.is_control()).take(40).collect();
    if l.trim().is_empty() { LABEL_MANUAL.to_owned() } else { l.trim().to_owned() }
}
