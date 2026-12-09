//! The control-plane keys this node pins (D-167).
//!
//! The agent accepts the control plane only if the key in its certificate
//! (SHA-256 of the SubjectPublicKeyInfo) is in this set; names and
//! addresses are not checked, so the node reaches Forge by any address.
//!
//! **Where.** On Linux nodes set up by the installer (the default state
//! directory) the set lives in `/var/lib/forge-agent-pins/pins.toml`,
//! owned by root and readable by the agent user, which cannot change it.
//! Only the root helper writes it, for a key announcement Forge signed with
//! its command key ([`apply_signed`]), and `forge-agent pins` run as root.
//! Elsewhere (Windows, where the agent is LocalSystem; a non-default state
//! directory, as in tests) it is `pins.toml` in the state directory.
//!
//! **Rotation.** Forge announces its current and next key in every
//! heartbeat reply. New ones are added; a pinned key Forge no longer
//! announces is marked retired and dropped [`RETIRED_KEPT`] later, so the
//! node still reaches a server that was rolled back meanwhile. At most
//! [`MAX_PINS`] keys are kept; keys added by hand (`pins add`) are never
//! retired by an announcement.
//!
//! **Replay and revocation.** Each announcement carries a sequence the
//! server bumps on every change of its key set. The file keeps the last
//! applied sequence and a digest of its keys: an older announcement, or one
//! with the same sequence and other keys, is refused. Fingerprints Forge
//! revoked are unpinned at once (never merely retired), remembered, and
//! never pinned again by an announcement; `pins add` asks for `--force`.

mod adopt;
mod messages;
mod paths;
mod set;
mod store;
mod types;

pub use adopt::*;
pub use messages::*;
pub use paths::*;
pub use store::*;
pub use types::*;

#[cfg(test)]
mod tests;
