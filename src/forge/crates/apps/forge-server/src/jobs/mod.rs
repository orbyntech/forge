//! Job kinds provided by the control plane. Later phases add deploy,
//! proxy and DNS jobs by registering more handlers.

pub mod app;
pub mod deploy;
pub mod docker_op;
mod in_place;
mod leave_endpoints;
mod node_fit;
mod stop_time;
pub mod swarm_rollout;
pub mod swarm_service;

pub use app::AppJob;
