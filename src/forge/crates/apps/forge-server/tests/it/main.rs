//! All forge-server integration tests in one binary.
//!
//! Each file under `tests/it/` is a module; the shared harness in
//! `tests/common/mod.rs` is compiled once. One binary instead of one per file
//! keeps linking time and `target/` size down: every integration test binary
//! statically links the whole server.
//!
//! Run one file's tests with a module filter, e.g.
//! `cargo test -p forge-server --test it api_authz::`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

#[path = "../common/mod.rs"]
mod common;

mod access_profiles;
mod account;
mod agent_binary_smoke;
mod agent_cert_renewal;
mod agent_link;
mod agent_pinning;
mod agent_rollout;
mod agent_updates;
mod alert_templates;
mod alerts;
// Needs the helpers of `analytics_worker`.
#[cfg(unix)]
mod analytics_queries;
mod analytics_settings;
// Every test in this module is Unix-only; its helpers are dead code elsewhere.
#[cfg(unix)]
mod analytics_worker;
mod analytics_worker_missing;
mod any_address;
mod api_authz;
mod app_deploy;
mod app_health;
mod app_mounts;
mod app_roots;
mod audit;
mod captcha;
mod cluster_modes;
mod clusters;
mod command_log;
mod compression;
mod console_access;
mod container_reads;
mod container_shell;
mod datastore;
mod deploy_from_ci;
mod deploy_strategy;
mod device_login;
mod docker_resources;
mod edge_security;
mod elevated_tokens;
mod endpoint_options;
mod endpoints;
mod enroll_limit;
mod environments;
mod fabric;
mod fake_sshd;
mod feeds;
mod files;
mod idempotency;
mod installer_docs;
mod jobs_list;
mod live_events;
mod log_search;
mod log_signals;
mod login_challenge;
mod login_grants;
mod mcp;
mod mcp_lifecycle;
mod names;
mod native_login;
mod notifications;
mod notifications_cli;
mod observations;
mod onboarding;
mod package_checks;
mod package_versions;
mod packages;
mod passkeys;
mod pins;
mod process_actions;
mod profile_reach;
mod reconcile;
mod recordings;
mod remote_commands;
mod remote_rules;
mod resume;
mod rollout_edges;
mod rollout_in_place;
mod rollout_rollback;
mod rollout_slots;
mod scale;
mod server_settings;
mod servers;
mod service_account_delete;
mod service_adopt;
mod service_alerts;
mod service_files;
mod service_places;
mod service_registry_auth;
mod service_secrets;
mod service_spec;
mod sftp;
mod silences;
mod stack_apply;
mod stack_deploys;
mod stack_versions;
mod stacks;
mod swarm;
mod tags;
mod terminal_accounts;
mod terminal_cli;
mod tunnels;
mod user_disable;
mod webhooks;
mod workspace;
