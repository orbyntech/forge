//! Docker images, volumes and networks on a node (D-157).
//!
//! A closed set of operations the root helper runs over the local Engine
//! API from a signed command, so every node can be managed without opening
//! its Docker API ([`crate::docker_tls`] is the opt-in for the full API).
//! Only plain local volumes and plain bridge or overlay networks can be
//! created: driver options can reach the host and are never accepted.
//! System networks and Forge's own networks cannot be removed.

mod events;
mod op;
mod remote;
mod validate;

#[cfg(test)]
mod tests;

pub use events::EventFilter;
pub use op::*;
pub use remote::*;
pub use validate::*;
