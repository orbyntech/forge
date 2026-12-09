//! The node's local log listener (D-142): a Seq-compatible
//! `POST /api/events/raw` that appends request bodies to the spool.
//!
//! It binds `127.0.0.1:5341`, the Docker bridge gateway (for containers,
//! which reach it as `forge-node` through `--add-host
//! forge-node:host-gateway`) and an optional extra address from the node
//! settings (a mesh address, once one exists). It never binds a wildcard
//! address, so the port is not reachable from the network.
//!
//! A request carries an ingest key in `X-Seq-ApiKey`. Its SHA-256 is
//! compared in constant time with the hashes the server sent for the
//! services placed on this node. The listener checks the key and the body
//! size and appends the body unparsed; the worker parses it. It answers
//! 429 while the spool is full or its disk is below the floor, and on
//! addresses other than loopback a per-key rate cap applies by default.

mod bind;
mod gate;
mod handle;

pub(crate) use crate::telemetry::node_analytics::now_ms;
pub use bind::*;
pub use gate::*;
pub use handle::*;

#[cfg(test)]
mod tests;
