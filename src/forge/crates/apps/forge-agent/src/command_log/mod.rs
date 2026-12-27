//! The commands people run in terminals Forge opened (D-325).
//!
//! The root helper listens to the kernel's process events (the `proc`
//! connector): every program a node starts, with its parent. A program that
//! descends from a terminal Forge opened belongs to that terminal:
//!
//! * a login terminal is recognised by the certificate it signed in with:
//!   sshd asks `forge-agent-helper ssh-principals` for it, and the key id
//!   that Forge's CA signed names the session;
//! * a container shell is started by the helper itself, which knows the
//!   session and asks Docker for the shell's process.
//!
//! Nothing on the node is configured for it, and nothing is read from the
//! keyboard. Shell built-ins (`cd`, `export`) start no program and are not
//! seen; each command carries its working directory instead. Whoever is
//! root on the node can get around this, so it is a record, not a barrier.
//!
//! Secrets are masked here ([`redact`]), before a command leaves the node.

#[cfg(target_os = "linux")]
mod buffer;
#[cfg(target_os = "linux")]
mod events;
#[cfg(target_os = "linux")]
mod procfs;
#[cfg(target_os = "linux")]
mod recorder;
#[cfg(not(target_os = "linux"))]
#[path = "unsupported.rs"]
mod recorder;
pub mod redact;
#[cfg(target_os = "linux")]
mod tracker;

pub use recorder::CommandLog;
