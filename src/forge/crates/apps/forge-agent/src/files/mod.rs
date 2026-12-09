//! File explorer operations (`files` command). On Linux they run in the root
//! helper; on Windows in the agent service (LocalSystem).
//!
//! Confinement, enforced here where the operation takes effect:
//! * Every operation is validated again (`FileOp::validate`) and every path
//!   it touches is checked against the protected-path policy (on the path as
//!   seen from the node, or from inside the container) before anything opens.
//! * The platform backend ([`Fs`]) resolves every path from the root's base
//!   handle one component at a time and never follows a link: Linux with
//!   `openat(O_NOFOLLOW)` and directory-relative calls, Windows by refusing
//!   reparse points. The written path is therefore the real path.
//! * Partial uploads are private (`0600`, root-owned on Linux) files next to
//!   their destination, hidden from listings, and moved into place only after
//!   their size and SHA-256 match.
//! * Trash and revisions live in Forge's agent data directory, a protected
//!   path, so no root can reach them directly.
//! * A native app's folder (`RootSpec::App`, Linux) is never worked on as
//!   root: [`app_worker`] runs each operation as the app's own account, with
//!   its trash and revisions in the app's store (D-083).

#[cfg(target_os = "linux")]
pub mod app_worker;
mod config;
mod error;
mod fs;
mod glob;
mod io;
#[cfg(unix)]
mod linux;
mod manage;
mod ops;
mod policy;
mod revisions;
mod run;
mod search;
mod support;
mod trash;
mod upload;
#[cfg(windows)]
mod windows;

pub use config::*;
pub(crate) use error::*;
pub(crate) use fs::*;
pub(crate) use io::*;
#[cfg(unix)]
pub(crate) use linux::Root;
pub(crate) use ops::*;
pub(crate) use policy::*;
pub use run::*;
pub(crate) use support::*;
#[cfg(windows)]
pub(crate) use windows::Root;

pub(crate) use crate::telemetry::node_analytics::now_ms;

#[cfg(test)]
mod tests;
