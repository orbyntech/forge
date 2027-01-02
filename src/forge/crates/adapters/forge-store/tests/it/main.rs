//! All forge-store integration tests in one binary: each file under
//! `tests/it/` is a module, so the crate links once instead of per file.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

mod activity;
mod alerts;
mod analytics_queries;
mod approvals;
mod audit;
mod command_log;
mod connectors;
mod console_fields;
mod datastore;
mod deploy;
mod deploy_feed;
mod files;
mod job_resolution;
mod jobs;
mod log_signals;
mod migrations;
mod node_environments;
mod notifications;
mod observations;
mod permissions;
mod sites;
mod stacks;
mod store;
