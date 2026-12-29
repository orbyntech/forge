//! Whether the services of installed packages run (D-352).
//!
//! A package job records the state it leaves behind. Between two jobs the
//! node tells: its agent reads the service units of the packages Forge names
//! in every heartbeat answer, and the list of the node's containers says it
//! for the packages that run in one.

use std::sync::Arc;

use forge_catalog::service_units::package_container;
use forge_core::model::{Installation, InstallationStatus};
use forge_core::ports::InstallationRepository;
use forge_core::{Clock, DomainResult, InstallationId, ServerId};
use forge_proto::package_states::{PackageState, WatchedPackage, WatchedPackages};
use serde::Deserialize;

const RUNNING: &str = "running";
const STOPPED: &str = "stopped";
const NOT_INSTALLED: &str = "not-installed";

/// A container of the node, as far as a package needs it.
#[derive(Debug, Deserialize)]
struct Container {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    state: String,
}

/// Records what nodes report about their packages.
#[derive(Debug, Clone)]
pub struct PackageStateReports {
    pub installations: Arc<dyn InstallationRepository>,
    pub clock: Arc<dyn Clock>,
}

/// Whether the package is on the node: one that is being installed or
/// removed has no state to report yet, or none any more.
fn settled(i: &Installation) -> bool {
    !matches!(i.status, InstallationStatus::Pending | InstallationStatus::Installing | InstallationStatus::Removing)
}

impl PackageStateReports {
    /// The packages `server` reports. A failed read is logged and names
    /// none: the agent then keeps what it was told last.
    pub async fn watched(&self, server: ServerId) -> Option<WatchedPackages> {
        let installed = match self.installations.list_installations(Some(server)).await {
            Ok(list) => list,
            Err(e) => {
                tracing::warn!(%server, error = %e, "reading the node's packages failed");
                return None;
            }
        };

        let packages = installed
            .iter()
            .filter(|i| settled(i))
            .map(|i| WatchedPackage {
                installation: i.id.to_string(),
                package: i.package.clone(),
                version: i.version.clone(),
            })
            .collect();

        Some(WatchedPackages { packages })
    }

    /// Records the states an agent read. Never fails the heartbeat.
    pub async fn observe(&self, server: ServerId, states: &[PackageState]) {
        let known = states
            .iter()
            .filter(|s| [RUNNING, STOPPED, NOT_INSTALLED].contains(&s.state.as_str()))
            .filter_map(|s| Some((s.installation.parse().ok()?, s.state.clone())))
            .collect();

        self.record(server, known).await;
    }

    /// Records the packages that run in a container from the node's full
    /// container list (`Heartbeat.app_states`).
    pub async fn observe_containers(&self, server: ServerId, containers_json: &str) {
        let containers: Vec<Container> = match serde_json::from_str(containers_json) {
            Ok(list) => list,
            Err(e) => return tracing::debug!(%server, error = %e, "malformed container list"),
        };

        match self.in_containers(server, &containers).await {
            Ok(states) => self.record(server, states).await,
            Err(e) => tracing::warn!(%server, error = %e, "reading the node's packages failed"),
        }
    }

    async fn in_containers(
        &self,
        server: ServerId,
        containers: &[Container],
    ) -> DomainResult<Vec<(InstallationId, String)>> {
        let installed = self.installations.list_installations(Some(server)).await?;

        Ok(installed
            .iter()
            .filter(|i| settled(i))
            .filter_map(|i| {
                let name = package_container(&i.package)?;
                let found = containers.iter().find(|c| c.name.as_deref() == Some(name));
                let state = found.map_or(NOT_INSTALLED, |c| if c.state == RUNNING { RUNNING } else { STOPPED });

                Some((i.id, state.to_owned()))
            })
            .collect())
    }

    async fn record(&self, server: ServerId, states: Vec<(InstallationId, String)>) {
        if states.is_empty() {
            return;
        }

        if let Err(e) = self.installations.observe_installations(server, &states, self.clock.now()).await {
            tracing::warn!(%server, error = %e, "recording the packages' states failed");
        }
    }
}
