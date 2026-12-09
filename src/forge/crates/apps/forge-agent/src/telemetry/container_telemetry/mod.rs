//! Logs and metrics of every Docker container on the node.
//!
//! Only the root helper touches the Docker socket. While collection is on,
//! its [`Collector`] watches `/events` and follows the output of every
//! running container (demultiplexed stdout and stderr, with Docker's
//! timestamps) into a bounded buffer that drops the oldest lines and counts
//! them. Once a minute it samples each container's resources.
//!
//! The agent polls the helper with the closed `container_telemetry` request
//! before each heartbeat: the request carries the node settings (on/off and
//! the exclude list, from the server) and acknowledges the batch the server
//! stored. The helper keeps one batch pending until it is acknowledged and
//! sends it again otherwise. Only an acknowledged batch moves the
//! per-container cursor, which the helper keeps in its root-only state
//! folder: after a restart of the helper, the agent or the server, following
//! resumes after the last stored line, so nothing is dropped and nothing
//! already stored is sent again (except a batch whose acknowledgement was
//! lost on the way back).
//!
//! The request is allowed without a signed command: it only reads, and what
//! it reads goes to Forge through the agent anyway. Turning collection off
//! or excluding containers only collects less.
//!
//! Logs (container output, journals and log files) are collected only for
//! the services the server lists in `log_apps` (by `forge.app` label);
//! metrics still cover every container not excluded. Without a list (an
//! older server) the logs of everything are collected.

mod buffer;
#[cfg(unix)]
mod collector;
mod demux;
#[cfg(unix)]
mod docker_api;
mod filter;
#[cfg(unix)]
mod follow;
#[cfg(unix)]
mod listener_port;
pub mod rows;
#[cfg(unix)]
mod sampling;
mod wire;

pub use buffer::*;
#[cfg(unix)]
pub use collector::Collector;
pub use demux::*;
pub use filter::*;
pub use wire::*;

#[cfg(test)]
mod tests;
