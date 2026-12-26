//! The job kinds of the nodes area: onboarding, agent commands, updates and
//! rollouts, packages, Docker endpoints, diagnostics and Swarm membership.

pub mod agent_command;
pub mod agent_rollout;
pub mod agent_update;
pub mod diagnostics;
pub mod docker_endpoint;
pub mod node_bootstrap;
pub mod node_op;
pub mod package;
pub mod package_versions;
pub mod swarm;
