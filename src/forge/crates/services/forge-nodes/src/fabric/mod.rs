//! The cluster fabric (D-172): each cluster's subnet, address plan and
//! internal domain, managed by Forge itself (no Swarm / K3s IPAM), and the
//! reconciler that keeps every member's WireGuard mesh on the plan.
//!
//! Leases are recomputed whenever the spec or pins change and whenever a
//! node joins or leaves the cluster ([`Fabrics::reallocate`]); existing
//! addresses are kept.

pub mod plan;
pub mod reconcile;

pub use plan::{FabricInput, FabricView, Fabrics, POOL_SETTING, Saved, ServiceOwner, Suggestion, network_node_names};
pub use reconcile::{FabricReconciler, ReconcilerPorts};
