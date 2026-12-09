//! Protocol of the privileged helper (`forge-agent-helper`).
//!
//! The helper runs as root/SYSTEM. It reads one JSON request per line: per
//! connection on its Unix socket (`serve`), or from stdin when run one-shot.
//! It accepts only the variants below. Arguments are validated before use;
//! there is no generic "run command" request. Package requests name a
//! catalog recipe compiled into the helper; parameters are re-validated here.

mod admission;
mod client;
mod container_op;
mod request;
mod response;

pub use admission::*;
pub use client::*;
pub use container_op::*;
pub use request::*;
pub use response::*;

#[cfg(test)]
mod tests;
