//! Deployments (#73): the `forge.deploy.yaml` document, the rollout policy a
//! release carries, slots, and the planner that turns a policy and the
//! current state of a service's nodes into an ordered list of steps.
//!
//! Everything here is pure: the control plane parses and plans, the job
//! executes the plan step by step.
//!
//! # Slots
//!
//! A service can run two copies side by side on one node, in slots `a` and
//! `b`. Each slot has its own container or systemd unit
//! (`forge-app-<ns>-<app>--<slot>`) and its own host ports from a pool, so a
//! new release starts next to the old one and takes traffic only after it
//! is ready. Strategies that never run two copies at once (recreate,
//! stop-first) deploy in place: into the slot that serves now, or into the
//! unslotted instance (`forge-app-<ns>-<app>`) of a service deployed before.

mod artifact;
mod durations;
mod parse;
mod planner;
mod policy;
mod program;
mod slots;
mod spec;

pub use artifact::*;
pub use durations::*;
pub use parse::*;
pub use planner::*;
pub use policy::*;
pub use program::*;
pub use slots::*;
pub use spec::*;

#[cfg(test)]
mod tests;
