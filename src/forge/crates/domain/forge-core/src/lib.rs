//! Orbyn Forge domain core.
//!
//! This crate is dependency-light on purpose: it holds the vocabulary of the
//! platform (identifiers, entities, roles, actions) and the *ports* — traits
//! that infrastructure crates implement. Higher-level crates depend on these
//! abstractions, never on concrete adapters (dependency inversion).

pub mod access;
pub mod access_windows;
pub mod activity;
pub mod alert_stats;
pub mod alerts;
pub mod allowed_hosts;
pub mod analytics;
pub mod analytics_sql;
pub mod audit_actions;
mod automatic_jobs;
pub mod backoff;
pub mod catalog;
pub mod client_address;
pub mod clock;
pub mod command_log;
pub mod csv;
pub mod datastore;
pub mod deploy;
pub mod deploy_feed;
mod entity_refs;
pub mod error;
pub mod files;
pub mod ids;
pub mod image_data;
pub mod ingress;
pub mod log_filter;
pub mod log_formats;
pub mod log_level;
pub mod log_signals;
pub mod log_text;
pub mod login_grants;
pub mod logs;
pub mod mail;
pub mod mail_brand;
pub mod model;
mod model_enums;
pub mod node_commands;
pub mod node_environments;
pub mod node_jobs;
pub mod node_logs;
pub mod node_volumes;
pub mod notifications;
pub mod observation;
pub mod package_versions;
pub mod passkey;
pub mod permissions;
pub mod pins;
pub mod ports;
pub mod public_address;
pub mod registries;
pub mod remote;
pub mod remote_requests;
pub mod remote_rules;
pub mod reserved_ports;
pub mod service_copies;
pub mod service_traffic;
pub mod shown_time;
pub mod sign_in;
pub mod silences;
pub mod spool;
pub mod stacks;
pub mod swarm;
pub mod tags;
pub mod terminal_recordings;
pub mod time_buckets;
pub mod tunnels;
pub mod webhooks;

pub use access::{AccessRequest, Action, AuthzContext, EntityKind, EntityRef, Principal, ResourceRef, Role};
pub use backoff::Backoff;
pub use clock::{Clock, ManualClock, NEVER_EXPIRES, SystemClock, Timestamp};
pub use error::{DomainError, DomainResult};
pub use ids::*;
