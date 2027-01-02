//! Cluster ingress profiles: the Nginx layout (standalone, active-standby or
//! active-active) on a cluster's edge nodes.
//!
//! Shared by the control plane (validation, upstream resolution) and the node
//! helper (rendering the global Nginx config and keepalived). Addresses and
//! internal names come from the Forge cluster network (see `fabric`); there is
//! no container orchestrator.

mod catch_all;
mod model;
mod op;
mod server_defaults;
mod take_over;
mod target;
mod traffic;
mod validate;
mod worker_limits;

pub use catch_all::*;
pub use model::*;
pub use op::*;
pub use server_defaults::*;
pub use take_over::*;
pub use target::*;
pub use traffic::*;
pub(crate) use validate::*;
pub use worker_limits::*;

#[cfg(test)]
mod take_over_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod traffic_tests;
