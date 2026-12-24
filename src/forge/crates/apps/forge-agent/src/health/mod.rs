//! Health checks of the apps on this node (issue #12, D-085).
//!
//! When the agent forwards a deploy to the helper it saves a small
//! descriptor of the app (no environment, no secrets) under
//! `<state>/health/`, with the app's health policy. The signed app command
//! `health` replaces the policy without a redeploy ([`apply`]). A background
//! loop runs Forge's default check of every described app every [`PERIOD`],
//! and each configured HTTP or TCP check at its own period
//! ([`crate::health::probe`]); each heartbeat carries the changes plus a
//! keep-alive per check at half its freshness.
//!
//! Default checks (no configuration needed):
//! - native service: the systemd unit is active, plus a TCP connect to its
//!   `listen_port` on 127.0.0.1 when one is set and no other app on this node
//!   declares the same port;
//! - container: running, and its image `HEALTHCHECK` is not `unhealthy`.
//!
//! Readiness reports the same as liveness unless the policy configures
//! readiness checks. Jobs have no default check.
//!
//! Configured checks: startup checks run until the first success
//! (`succeeded`) or until they failed `failure_threshold` times
//! (`exhausted`), once per workload generation; readiness and liveness
//! checks stay `pending` until every startup check succeeded.
//!
//! Exec and shell checks are run by the node's helper, as the app's own
//! account or in its container ([`crate::health::exec`], D-111): the agent
//! names the check, the helper runs what Forge signed. Headers with a vault
//! reference get their value from Forge just before the probe
//! ([`crate::health::secrets`]). A check that can't be run that way (no
//! Landlock, not Linux, Forge refuses the value) reports `unknown` with the
//! reason; `unknown` is not a failure and a startup check in that state
//! holds nothing back.

pub mod error;
pub mod exec;
pub mod probe;
pub mod secrets;

mod checks;
mod descriptor;
mod runner;
mod tracked;
pub mod units;

#[cfg(test)]
mod tests;

pub(crate) use checks::*;
pub use descriptor::*;
pub use runner::*;
pub use tracked::*;
