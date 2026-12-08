//! `forge clusters network`: the cluster network (the encrypted WireGuard
//! mesh and each node's container network, D-172) through
//! `/api/v1/clusters/{id}/fabric`. `set` saves the plan; `apply` brings the
//! nodes to it; `resync` retries one node; `remove` takes it off them.

mod command;
mod fetch;
mod render;
mod run;
mod spec;
mod views;

#[cfg(test)]
mod tests;

pub use command::*;
pub use run::*;
