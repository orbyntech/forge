//! What agents report about the containers of services, recorded on the
//! instances: state, exit code and drift.

use forge_core::ports::{InstanceObservation, StatusSwap};
use forge_core::service_copies::{STATE_MISSING, ServiceCopies, ServiceCopy};
use forge_core::{DomainResult, ServerId, ServiceId};
use serde::Deserialize;
use serde_json::Value;

use super::{ServiceReconciler, swarm_managed};

/// One container row an agent pushes (`Heartbeat.app_states`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AppStateRow {
    /// `<environment>/<service>` (label `forge.app`).
    pub app: String,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub container_id: String,
    /// The image's `HEALTHCHECK` result; empty without one and from older agents.
    #[serde(default)]
    pub health: String,
    /// The container's name. Newer agents send it on every row, including
    /// containers without `forge.app`, so an adopted service (D-180) is
    /// followed by name. `None` from older agents.
    #[serde(default)]
    pub name: Option<String>,
}

/// What a push says about an adopted service's container (D-180), matched
/// by name. `names` is the agent's word that the rows name every container
/// (an empty push then means the container is gone). Without it, `None`
/// unless some row carries a name, so nothing is concluded from an older
/// agent's push.
#[must_use]
pub fn observe_adopted(rows: &[AppStateRow], container: &str, names: bool) -> Option<Observed> {
    adopted_row(rows, container, None, names).map(|(o, _)| o)
}

/// [`observe_adopted`], matching the container by its last known `id`
/// first, then by name; also returns the matched row's container id.
#[must_use]
pub fn adopted_row(
    rows: &[AppStateRow],
    container: &str,
    id: Option<&str>,
    names: bool,
) -> Option<(Observed, Option<String>)> {
    if !names && !rows.iter().any(|r| r.name.is_some()) {
        return None;
    }

    let by_id = id.filter(|i| !i.is_empty()).and_then(|i| rows.iter().find(|r| r.container_id == i));
    let seen = by_id.or_else(|| rows.iter().find(|r| r.name.as_deref() == Some(container)));

    Some(match seen {
        Some(r) => (
            Observed { state: r.state.clone(), exit_code: r.exit_code, drifted: None },
            Some(r.container_id.clone()).filter(|c| !c.is_empty()),
        ),
        None => (Observed { state: STATE_MISSING.into(), exit_code: None, drifted: None }, None),
    })
}

/// The container of an adopted service for Forge's default check: such a
/// service was never deployed, so its node has no check of its own (D-352).
fn adopted_copies(service: ServiceId, rows: &[AppStateRow], id: Option<&str>) -> ServiceCopies {
    let copies = rows
        .iter()
        .filter(|r| id.is_some_and(|i| r.container_id == i))
        .map(|r| ServiceCopy {
            name: r.name.clone().unwrap_or_else(|| r.container_id.clone()),
            container_id: r.container_id.clone(),
            state: r.state.clone(),
            exit_code: r.exit_code,
            health: r.health.clone(),
        })
        .collect();

    ServiceCopies { service, copies, one_off: false }
}

/// What a push says about one instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
    pub state: String,
    pub exit_code: Option<i64>,
    /// `Some(true)` when no container runs the deployed release; `None`
    /// when unknown (no deployed release recorded, or no container).
    pub drifted: Option<bool>,
}

/// Reads the rows of the instance labelled `label` (a service may run in
/// two slots). The container of the deployed release speaks for it, then a
/// running one, then any.
#[must_use]
pub fn observe(rows: &[AppStateRow], label: &str, deployed_release: Option<&str>) -> Observed {
    let mine: Vec<&AppStateRow> = rows.iter().filter(|r| r.app == label).collect();

    if mine.is_empty() {
        return Observed { state: STATE_MISSING.into(), exit_code: None, drifted: None };
    }

    let deployed = |r: &&&AppStateRow| deployed_release.is_some_and(|d| r.release == d);
    let running = |r: &&&AppStateRow| r.state == "running";
    let pick = mine
        .iter()
        .find(|r| deployed(r) && running(r))
        .or_else(|| mine.iter().find(deployed))
        .or_else(|| mine.iter().find(running))
        .unwrap_or(&mine[0]);
    let drifted = deployed_release.map(|d| !mine.iter().any(|r| r.release == d));

    Observed { state: pick.state.clone(), exit_code: pick.exit_code, drifted }
}

impl ServiceReconciler {
    /// Records one node's push of its service containers: each instance's
    /// state and exit code, and drift. Returns the containers of adopted
    /// services, for their default check. Never fails the heartbeat.
    pub async fn observe_node(&self, server: ServerId, states_json: &str, names: bool) -> Vec<ServiceCopies> {
        let rows: Vec<AppStateRow> = match serde_json::from_str(states_json) {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!(%server, error = %e, "malformed service container states");
                return Vec::new();
            }
        };

        self.apply_observation(server, &rows, names).await.unwrap_or_else(|e| {
            tracing::warn!(%server, error = %e, "recording service container states failed");
            Vec::new()
        })
    }

    async fn apply_observation(
        &self,
        server: ServerId,
        rows: &[AppStateRow],
        names: bool,
    ) -> DomainResult<Vec<ServiceCopies>> {
        let now = self.clock.now();
        let mut reports = Vec::new();
        let mut adopted = Vec::new();

        for app in self.services.list_server_services(server).await? {
            if app.runtime != forge_core::model::Runtime::Container || swarm_managed(&app) {
                continue;
            }

            // An adopted container has no `forge.app` label (D-180): only
            // its running or stopped state is recorded, by name. It is
            // never restarted or redeployed, and has no drift.
            if let Some(container) = &app.adopted_from {
                let Some((seen, cid)) = adopted_row(rows, container, app.adopted_id.as_deref(), names) else {
                    continue;
                };

                adopted.push(adopted_copies(app.id, rows, cid.as_deref()));

                // A new id under the adopted name is a replaced container
                // (recreated by hand or by Compose): followed from now on.
                if let Some(cid) = cid.filter(|c| app.adopted_id.as_deref() != Some(c.as_str())) {
                    if let Some(old) = &app.adopted_id {
                        tracing::info!(service = %app.id, %server, old = %old, new = %cid, "adopted container was replaced");
                    }

                    self.services.set_adopted_id(app.id, &cid).await?;
                }

                let report = InstanceObservation { state: Some(seen.state), exit_code: seen.exit_code, at: now };
                reports.push((app.id, report));

                continue;
            }

            let instances = self.services.list_instances(app.id).await?;
            let Some(i) = instances.into_iter().find(|i| i.server_id == server) else { continue };
            let env = app.spec.get("environment").and_then(Value::as_str).unwrap_or_default();
            let seen = observe(rows, &format!("{env}/{}", app.name), i.deployed_release.as_deref());
            let report = InstanceObservation { state: Some(seen.state), exit_code: seen.exit_code, at: now };
            reports.push((app.id, report));

            let swap = match (seen.drifted, &i.status) {
                (Some(true), forge_core::model::InstanceStatus::Deployed) => {
                    Some((forge_core::model::InstanceStatus::Deployed, forge_core::model::InstanceStatus::Drifted))
                }
                (Some(false), forge_core::model::InstanceStatus::Drifted) => {
                    Some((forge_core::model::InstanceStatus::Drifted, forge_core::model::InstanceStatus::Deployed))
                }
                _ => None,
            };

            if let Some((from, to)) = swap {
                let change = StatusSwap { from, to, error: None, at: now };
                self.services.swap_instance_status(app.id, server, &change).await?;
            }
        }

        self.services.observe_instances(server, &reports).await?;

        Ok(adopted)
    }
}
