//! Forge network fabric: the per-cluster address plan.
//!
//! Forge itself owns cluster addressing (no Swarm / K3s IPAM). A cluster gets
//! one IPv4 subnet, carved into fixed regions:
//!
//! | Region | `/16` cluster (large) | `/24` cluster (small) |
//! | --- | --- | --- |
//! | reserved (gateway, ingress VIPs) | `.0.1 – .0.15` | `.1 – .15` |
//! | node mesh addresses | `.0.16 – .0.254` | `.16 – .31` |
//! | service VIPs | `.1.0/24` | `.32 – .95` |
//! | per-node instance blocks | `/24` each from `.10.0` | `/28` each from `.96` |
//!
//! Allocation is stable: existing leases are kept, new owners take the lowest
//! free slot, and pinned (manual) leases are validated and never moved.
//! Everything here is pure and unit-tested; storage and transport live elsewhere.

mod allocate;
mod cidr;
mod iface;
mod layout;
mod mesh;
mod op;

pub use allocate::*;
pub use cidr::*;
pub use iface::*;
pub use layout::*;
pub use mesh::*;
pub use op::*;

#[cfg(test)]
mod tests;
