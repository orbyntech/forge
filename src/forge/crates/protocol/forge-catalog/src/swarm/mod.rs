//! Docker Swarm membership and node management on a node (D-154).
//!
//! The root helper runs these operations from a signed command only, over the
//! local Docker Engine API. Join tokens travel in signed commands and results
//! only; the agent never logs them, and the control plane stores them sealed.
//!
//! * [`SwarmOp::Status`] reports whether the node is in a swarm, and its role.
//! * [`SwarmOp::Init`] creates a swarm with this node as the first manager.
//! * [`SwarmOp::Join`] joins an existing swarm as a worker or manager.
//! * [`SwarmOp::Leave`] leaves the swarm.
//! * [`SwarmOp::JoinTokens`] and [`SwarmOp::RotateTokens`] (managers only).
//! * [`SwarmOp::Nodes`], [`SwarmOp::NodeUpdate`], [`SwarmOp::NodeRemove`]
//!   (managers only): the swarm's node list and lifecycle.

mod op;
mod status;
mod validate;

#[cfg(test)]
mod tests;

pub use op::*;
pub use status::*;
