//! `forge swarm`: everything Docker Swarm in one place (D-154, D-171):
//! membership and nodes, stacks, secrets and configs, networks, volumes,
//! services and converting a cluster. Each command calls the same API as the
//! console; the server authorizes, asks for MFA and audits.

mod commands;
mod common;
mod objects;
mod run;
mod stacks;
mod stats;
mod volumes;

#[cfg(test)]
mod tests;

pub use commands::*;
pub use run::*;
