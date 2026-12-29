//! Whether the services of the packages Forge installed run (D-352).
//!
//! Forge names the packages; which unit each one runs as comes from this
//! agent's own catalogue. Reading a unit's state needs no root.

use std::hash::{Hash, Hasher};

use forge_catalog::service_units::{service_units, windows_service};
use forge_proto::package_states::{PackageState, PackageStates, WatchedPackage};

use crate::error::AgentResult;
use crate::health::units::{LastPush, due};

/// Most packages reported; a node has a few.
const MAX_PACKAGES: usize = 200;

/// The state of every watched package that runs a service, with the list's
/// hash, when it changed since `last` or is due to be said again. `None`
/// when the service manager does not answer: a wrong `stopped` would raise
/// an alarm.
pub async fn poll(watched: &[WatchedPackage], last: LastPush) -> Option<(PackageStates, u64)> {
    if watched.is_empty() || !crate::health::service_manager_present() {
        return None;
    }

    let mut packages = Vec::new();

    for w in watched.iter().take(MAX_PACKAGES) {
        let names = names(w);

        if names.is_empty() {
            continue;
        }

        match state_of(&names).await {
            Ok(state) => packages.push(PackageState { installation: w.installation.clone(), state: state.into() }),
            Err(e) => {
                tracing::debug!(package = %w.package, error = %e, "reading a package's service state failed");
                return None;
            }
        }
    }

    let mut hasher = std::hash::DefaultHasher::new();
    packages.hash(&mut hasher);
    let hash = hasher.finish();

    due(last, hash).then_some((PackageStates { packages }, hash))
}

/// The services the package may run as on this system.
fn names(w: &WatchedPackage) -> Vec<String> {
    if cfg!(windows) {
        return forge_catalog::find(&w.package).and_then(|p| windows_service(p, &w.version)).into_iter().collect();
    }

    service_units(&w.package, &w.version)
}

/// The state of the first of `names` that exists.
async fn state_of(names: &[String]) -> AgentResult<&'static str> {
    for name in names {
        if let Some(running) = running(name).await? {
            return Ok(if running { "running" } else { "stopped" });
        }
    }

    Ok("not-installed")
}

/// Whether the service runs; `None` when there is none of this name.
#[cfg(target_os = "linux")]
async fn running(name: &str) -> AgentResult<Option<bool>> {
    let active = super::unit_active_state(name).await?;

    Ok(active.map(|(state, _)| matches!(state.as_str(), "active" | "reloading")))
}

/// Whether the service runs; `None` when there is none of this name.
#[cfg(not(target_os = "linux"))]
async fn running(name: &str) -> AgentResult<Option<bool>> {
    use super::ServiceState;

    Ok(match super::platform().status(name).await? {
        ServiceState::NotFound => None,
        state => Some(state == ServiceState::Running),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn nothing_is_reported_without_a_watched_service() {
        assert!(poll(&[], None).await.is_none());
        let runtime = WatchedPackage { package: "nodejs".into(), version: "22".into(), ..Default::default() };
        assert!(names(&runtime).is_empty(), "a language runtime has no service");
        let unknown = WatchedPackage { package: "from-a-newer-server".into(), ..Default::default() };
        assert!(names(&unknown).is_empty());
    }
}
