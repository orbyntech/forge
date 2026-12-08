//! Health policies: startup, readiness and liveness checks of one
//! service (issue #12, D-085).
//!
//! One typed model drives the console's form, its YAML view, the API and
//! the node's probe executor. [`HealthPolicy::validate`] is the
//! authoritative check; the console mirrors it for inline errors.
//!
//! Security rules (D-085):
//! - HTTP and TCP probes target the workload itself by default (`host`
//!   empty = 127.0.0.1 for native apps, the container's own address for
//!   containers). Any other host must be set explicitly with
//!   `allow_remote_host`, which needs `health.configure`; link-local and
//!   cloud metadata addresses are always refused. Hosts are re-checked on
//!   the node when the probe connects.
//! - Exec and shell probes run as the app's own account (native apps,
//!   D-081) or inside the container: never as root or the node helper.
//! - Secret header values are vault references (`vault:<id>`), resolved on
//!   the node at probe time; plain values of sensitive headers are refused.

mod address;
mod apply;
mod model;
mod summary;
mod validate;

pub use address::*;
pub use apply::*;
pub use model::*;
pub use summary::*;
pub use validate::*;

#[cfg(test)]
mod tests;
