//! `forge services`: the service file and Docker Swarm subcommands (the rest
//! of the group is still in `rescmd`).

mod file;
mod swarm;

pub use file::*;
pub use swarm::*;
