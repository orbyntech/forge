//! `forge services`: list, create, deploy and manage services, their files,
//! logs and service file, and their Docker Swarm subcommands.

mod app_files;
mod commands;
pub(crate) mod file;
mod health;
mod logs;
mod run;
mod swarm;
mod view;

#[cfg(test)]
mod tests;

pub(crate) use app_files::*;
pub use commands::*;
pub use file::*;
pub(crate) use health::*;
pub(crate) use logs::*;
pub use run::*;
pub use swarm::*;
pub(crate) use view::*;
