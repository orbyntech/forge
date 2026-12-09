//! Docker Engine API over `/var/run/docker.sock` (root helper only).
//!
//! Access to the Docker socket is root-equivalent, so the unprivileged agent
//! never gets it; the helper exposes a closed set of operations instead and
//! returns container environment values (they often hold secrets) only when
//! the signed `inspect` command asks for them (`reveal_env`, MFA on the server).

mod api;
mod containers;
mod exec;
mod exec_run;
mod transport;
mod views;

pub use api::*;
pub use containers::*;
pub use exec::*;
pub use exec_run::*;
pub use transport::*;
pub use views::*;

#[cfg(test)]
mod tests;
