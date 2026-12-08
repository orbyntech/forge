//! A Forge container service as a Docker Swarm service (D-154).
//!
//! In a Swarm cluster a container service is one Swarm service named
//! `<environment>-<service>`, scheduled by the swarm. [`SwarmSettings`] holds
//! what Swarm needs beyond the container itself (replicas, placement,
//! restart and update behaviour); [`service_spec`] turns an [`AppSpec`] and
//! its settings into the Engine API's `ServiceSpec`.

mod def;
mod engine_spec;
mod ha;
mod names;
mod settings;
mod validate;

#[cfg(test)]
mod object_tests;
#[cfg(test)]
mod tests;

pub use def::*;
pub use ha::*;
pub use names::*;
pub use settings::*;
