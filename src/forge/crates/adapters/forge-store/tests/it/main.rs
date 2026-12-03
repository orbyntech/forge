//! All forge-store integration tests in one binary: each file under
//! `tests/it/` is a module, so the crate links once instead of per file.
#![allow(clippy::unwrap_used)]

mod alerts;
mod approvals;
mod audit;
mod deploy;
mod files;
mod log_signals;
mod migrations;
mod notifications;
mod observations;
mod permissions;
mod sites;
mod stacks;
mod store;
