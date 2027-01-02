//! Request and response bodies of the REST API, shared by `forge-server` and
//! `forge-cli` (D-216). Plain data: no logic and no I/O. The JSON form of
//! every type is part of the API, so a change here is an API change.
//!
//! With the `schema` feature each type also derives `schemars::JsonSchema`
//! for the server's OpenAPI document.

pub mod access;
pub mod agent_update;
pub mod alert;
pub mod api_key;
pub mod cluster;
pub mod deployment;
pub mod docker;
pub mod environment;
pub mod fabric;
pub mod file;
pub mod log;
pub mod name;
pub mod node;
pub mod package;
mod present;
pub mod process;
pub mod project;
pub mod registry;
pub mod remote_access;
pub mod remote_rules;
pub mod server_setting;
pub mod service;
pub mod service_account;
pub mod setting;
pub mod silence;
pub mod stack;
pub mod swarm;
pub mod system;
pub mod tag;
pub mod tenancy;
pub mod webhook;
