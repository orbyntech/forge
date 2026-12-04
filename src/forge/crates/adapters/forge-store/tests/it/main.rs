//! All forge-store integration tests in one binary: each file under
//! `tests/it/` is a module, so the crate links once instead of per file.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

mod alerts;
mod audit;
mod connectors;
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
