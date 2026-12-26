//! Which versions of a package can be installed (D-323).
//!
//! OS packages: what each node's repositories offer, read on the node by the
//! `available` recipe action (`package.versions` jobs). Container packages:
//! the tags of their image, read from the registry by the server. Both are
//! stored with the time they were read, refreshed once a day and on demand;
//! a failed read keeps the last good list. Release lines, LTS and end of
//! life come from the vendor data of `package_updates`.

pub mod containers;
pub mod images;
mod list;
mod refresh;
mod resolve;

use std::sync::Arc;

use forge_core::Clock;
use forge_core::package_versions::{ImageTagSource, PackageVersionRepository};
use forge_core::ports::{InstallationRepository, ServerRepository};
use forge_core::tags::FactsRepository;
use forge_jobs::JobEngine;

pub use list::{ListedVersion, NodeState, Sources, VersionFilter, VersionList, VersionSource, build_list};
pub use refresh::Refreshed;
pub(crate) use resolve::validated;
pub use resolve::{Choice, Chosen};

/// The node fact an agent sends when it can list versions and install an
/// exact one of every package.
pub const VERSIONS_FACT: &str = "package_versions";

/// Whether the agent that sent `facts` can do that.
fn agent_can(facts: &serde_json::Value) -> bool {
    facts.get(VERSIONS_FACT).and_then(serde_json::Value::as_bool) == Some(true)
}

/// The version catalog, over the ports it needs.
#[derive(Debug, Clone)]
pub struct VersionCatalog {
    pub versions: Arc<dyn PackageVersionRepository>,
    pub registry: Arc<dyn ImageTagSource>,
    pub servers: Arc<dyn ServerRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    pub facts: Arc<dyn FactsRepository>,
    pub jobs: Arc<JobEngine>,
    pub clock: Arc<dyn Clock>,
}

#[cfg(test)]
mod tests;
