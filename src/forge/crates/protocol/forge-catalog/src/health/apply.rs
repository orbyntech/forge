//! What a node needs to run a service's checks, and its revision.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use super::HealthPolicy;

/// What a node needs to run a service's checks: sent with the signed
/// app command `health` when the policy changes without a redeploy, and
/// again when a node reports results under another revision. No
/// environment, no secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplySpec {
    pub environment: String,
    pub name: String,
    pub runtime: crate::apps::Runtime,
    #[serde(default)]
    pub listen_port: Option<u16>,
    #[serde(default)]
    pub policy: HealthPolicy,
    /// [`revision`] of `listen_port` and `policy`.
    pub revision: i64,
    /// Addresses of the fleet's other nodes when the policy was sent, at
    /// most [`MAX_FLEET_ADDRESSES`]: a probe to a remote host is refused on
    /// the node when the host resolves to one of them. Not part of the
    /// revision, so a fleet change alone does not send the policy again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fleet: Vec<IpAddr>,
    /// The copy the checks run against (#73): `a`/`b` for a slot, empty for
    /// the single instance. `listen_port` and the policy's ports are the
    /// slot's already. Not part of the revision.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub slot: String,
    /// The adopted systemd unit (D-186) the default check reads instead of
    /// Forge's own unit; empty otherwise. Not part of the revision.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

/// Most fleet addresses sent with a policy ([`ApplySpec::fleet`]).
pub const MAX_FLEET_ADDRESSES: usize = 2048;

/// Identifies what a node checks a service with. `0` stands for "no
/// policy, default checks only", which is also what a node reports right
/// after a deploy; every other policy gets a positive number from its
/// content (FNV-1a over the JSON form), so the same policy always has the
/// same revision.
#[must_use]
pub fn revision(listen_port: Option<u16>, policy: &HealthPolicy) -> i64 {
    if policy.is_empty() {
        return 0;
    }

    let text = serde_json::to_string(&(listen_port, policy)).unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;

    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }

    i64::try_from(h >> 1).unwrap_or(i64::MAX).max(1)
}
