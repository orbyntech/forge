//! The nodes area (D-208): enrolment and the installer, node facts and the
//! addresses nodes advertise, the control-plane key agents pin, agent
//! packages and updates, terminal logins, quick node commands, Swarm cluster
//! membership, and the job handlers for nodes.

pub mod agent_dist;
pub mod agent_keys;
pub mod agent_update_overview;
pub mod agent_update_policy;
pub mod agent_updates;
pub mod clusters;
pub mod commands;
pub mod container_reads;
pub mod enrolment;
pub mod environments;
pub mod error;
pub mod fabric;
pub mod facts;
pub mod fleet_containers;
pub mod hostname;
pub mod install;
pub mod jobs;
pub mod mesh;
pub mod names;
pub mod node_addresses;
pub mod node_fit;
pub mod node_logins;
pub mod node_rpc;
pub mod onboarding;
pub mod package_states;
pub mod package_updates;
pub mod package_versions;
pub mod packages;
pub mod revocation;
pub mod swarm;

pub use error::{NodesError, NodesResult};
