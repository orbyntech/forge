//! Container platform commands (D-154 … D-160): Docker Swarm clusters and
//! services, a node's Docker images, volumes and networks, registries, deploy
//! webhooks and compose templates. Each command calls the same API as the
//! console; the server authorizes, asks for MFA and audits.

mod cluster;
mod common;
mod docker_commands;
mod docker_run;
mod registries;
mod service;
mod templates;
mod webhooks;

#[cfg(test)]
mod tests;

pub use cluster::*;
pub use common::*;
pub use docker_commands::*;
pub use docker_run::*;
pub use registries::*;
pub use service::*;
pub use templates::*;
pub use webhooks::*;
