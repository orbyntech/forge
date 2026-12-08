//! Job kinds provided by the control plane. Later phases add deploy,
//! proxy and DNS jobs by registering more handlers.

pub mod app;
pub mod deploy;
pub mod docker_op;
pub mod stack;
pub mod stack_rollout;
pub mod swarm_rollout;
pub mod swarm_service;
pub mod swarm_stack;

pub use agent_command::AgentCommandJob;
pub use app::AppJob;
pub use forge_nodes::jobs::diagnostics::{DiagnosticsJob, KIND as DIAGNOSTICS_KIND};
pub use forge_nodes::jobs::{
    agent_command, agent_rollout, agent_update, docker_endpoint, node_bootstrap, node_op, package, swarm,
};
pub use node_bootstrap::NodeBootstrapJob;
pub use package::PackageJob;
pub use stack::StackJob;
