//! Request and response bodies of the REST API, shared by `forge-server` and
//! `forge-cli` (D-216). Plain data: no logic and no I/O. The JSON form of
//! every type is part of the API, so a change here is an API change.
//!
//! With the `schema` feature each type also derives `schemars::JsonSchema`
//! for the server's OpenAPI document.

pub mod alert;
pub mod deployment;
pub mod file;
pub mod log;
pub mod project;
pub mod service;
pub mod silence;
pub mod stack;
pub mod swarm;
