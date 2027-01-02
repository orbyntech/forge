//! Package updates (D-035): what is installed, which newer build the node's
//! package repositories offer, and what the vendor has released. A
//! background loop refreshes vendor release lines daily (endoflife.date)
//! and asks nodes for their builds every six hours, each node at its own
//! moment within 15 minutes (`schedule`), as the principal of each
//! installation's last job (the job engine re-authorizes every step).

mod auto;
mod releases;
mod rows;
mod schedule;
mod service;

pub use releases::parse_releases;
pub use rows::{UpdateRow, Upstream, checkable, row};
pub use schedule::{PlannedCheck, node_delay};
pub use service::{PackageUpdates, check_policy};

#[cfg(test)]
mod tests;
