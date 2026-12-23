//! Agent self-update (GitHub issue #4), done by the root helper on Linux.
//!
//! 0. Take the update lock (`update.lock`, an OS file lock): a second request is
//!    refused as `busy`. Finish or undo a swap an earlier helper left
//!    half done ([`recover_in`]). Nothing to do when the installed files
//!    already have the requested hashes; refuse an older version as
//!    `downgrade` unless the command allows it.
//! 1. Download the agent and helper for this architecture from the control
//!    plane (`<base>/agent/download/linux/<arch>/<binary>`, fixed `curl`
//!    argv, size-capped) into a staging directory of its own.
//! 2. Verify each against the SHA-256 in the **signed** command; dry-run
//!    `forge-agent --version` and `forge-agent-helper --version` and require
//!    the expected version from both.
//! 3. Write the intent marker (old and new hashes), then per binary: copy to
//!    `<bin>.new` next to it, fsync, hash it again, keep the current one as
//!    `<bin>.prev`, rename `.new` over it and fsync the folder. Then the
//!    pending marker, and the intent marker goes.
//! 4. Restart helper and agent through `systemd-run` (after this reply).
//!
//! forge-dns goes through the same steps, swap and rollback when the node
//! has it installed and the command names another build (D-295). It is
//! restarted only when it runs.
//!
//! The staging folder and the authoritative pending marker live in
//! [`HELPER_STATE`], a root-only (0700) folder: the agent user cannot swap a
//! staged binary between the checksum check, the dry run and the install, nor
//! point the marker at another file. The agent sees a copy of the marker in
//! its own state folder ([`marker`]); root writes that copy without following
//! links and trusts its content only for an update an older helper started.
//!
//! Rollback: the helper's watchdog ([`watchdog`]) restores `*.prev` when the
//! new agent has not confirmed ([`confirm`], after its first good heartbeat)
//! within [`CONFIRM_WITHIN`], after more than [`MAX_STARTS`] helper starts
//! with the marker still present, or as soon as systemd has restarted the
//! agent [`MAX_STARTS`] times since the swap (an agent-only crash loop).

mod capability;
mod host;
mod install;
mod state;
mod update;

#[cfg(test)]
mod tests;

pub use capability::*;
pub use host::*;
pub use install::*;
pub use state::*;
pub use update::*;
