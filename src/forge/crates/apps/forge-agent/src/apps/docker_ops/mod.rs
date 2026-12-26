//! Docker images, volumes and networks on this node (D-157), run by the root
//! helper over the local Engine API. The operations are the closed set in
//! [`forge_catalog::docker_ops::DockerOp`], validated before they get here.
//! Networks are inspected first, so a protected network cannot be reached
//! by its id. Registry credentials are passed as a header and never logged.

mod engine;
mod event_log;
mod exits;
mod guards;
mod run;
mod views;

pub use engine::*;
pub use event_log::EventLog;
use guards::*;
pub use run::*;
pub(crate) use views::*;

#[cfg(test)]
mod tests;
