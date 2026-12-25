//! Runs services on the node (root, inside `forge-agent-helper`).
//!
//! Native apps (services and jobs) run as their own unprivileged system user
//! under systemd, or under `forge-agent-helper supervise` where there is no
//! systemd (containers, minimal VMs). Containers go through the Docker Engine
//! API. Paths and names come from [`forge_catalog::AppSpec`], which the helper
//! validates before anything is written.
//!
//! Also here: Docker images, volumes and networks, catalog recipes, and the
//! secret files of native services.

#[cfg(unix)]
pub mod docker_ops;
pub mod error;
pub mod recipes;
#[cfg(unix)]
pub mod secret_files;

#[cfg(unix)]
mod account;
#[cfg(unix)]
mod common;
#[cfg(unix)]
mod container;
#[cfg(unix)]
mod first_check;
#[cfg(unix)]
mod launcher;
#[cfg(unix)]
mod logs;
#[cfg(unix)]
mod native;
#[cfg(unix)]
mod own;
#[cfg(unix)]
mod ports;
#[cfg(unix)]
mod pull;
#[cfg(unix)]
mod ready;
#[cfg(unix)]
mod stage;
#[cfg(unix)]
mod state;
#[cfg(unix)]
mod supervise;

#[cfg(unix)]
#[cfg(test)]
mod tests;

#[cfg(unix)]
pub use account::*;
#[cfg(unix)]
pub(crate) use common::*;
#[cfg(unix)]
pub(crate) use container::*;
#[cfg(unix)]
pub(crate) use launcher::*;
#[cfg(unix)]
pub use logs::*;
#[cfg(unix)]
pub(crate) use native::*;
#[cfg(unix)]
pub(crate) use own::*;
#[cfg(unix)]
pub(crate) use pull::*;
#[cfg(unix)]
pub(crate) use ready::*;
#[cfg(unix)]
pub(crate) use stage::*;
#[cfg(unix)]
pub use state::*;
#[cfg(unix)]
pub use supervise::*;
