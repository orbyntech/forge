//! Runs services on the node (root, inside `forge-agent-helper`).
//!
//! Native apps (services and jobs) run as their own unprivileged system user
//! under systemd, or under `forge-agent-helper supervise` where there is no
//! systemd (containers, minimal VMs). Containers go through the Docker Engine
//! API. Paths and names come from [`forge_catalog::AppSpec`], which the helper
//! validates before anything is written.

mod account;
mod common;
mod container;
mod launcher;
mod logs;
mod native;
mod pull;
mod ready;
mod stage;
mod state;
mod supervise;

#[cfg(test)]
mod tests;

pub use account::*;
pub(crate) use common::*;
pub(crate) use container::*;
pub(crate) use launcher::*;
pub use logs::*;
pub(crate) use native::*;
pub(crate) use pull::*;
pub(crate) use ready::*;
pub(crate) use stage::*;
pub use state::*;
pub use supervise::*;
