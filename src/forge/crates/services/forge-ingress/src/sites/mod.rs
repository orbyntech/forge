//! Sites (ingress endpoints): their storage, edges and upstreams, and
//! applying them on their edges. The handlers in `forge-server` authorize
//! and audit; these use cases only act on what they were handed.

mod apply;
mod edges;
mod reach;
mod renewal;
mod service;

pub use edges::{edges_of, spec_of};
pub use reach::{EdgeCheck, EdgeFinding, NotChecked};
pub use renewal::{RENEW_AT_DAYS, due};
pub use service::Sites;
