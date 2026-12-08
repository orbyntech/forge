//! How each App Store package fits into Forge: what it is used for, what it
//! exports to services, the services and paths it owns on the node, and
//! the Forge features that build on it. Shown on the package's page.

mod databases;
mod infra;
mod model;
mod ops;
mod runtimes;
mod web;

pub use model::*;

#[cfg(test)]
mod tests;
