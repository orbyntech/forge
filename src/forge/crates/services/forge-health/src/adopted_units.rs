//! The systemd units of services: adopted ones (D-186, D-298) with their
//! checks and state, and the state of Forge's own (D-352).
//!
//! An adopted unit is never deployed, so no deploy tells the node to check
//! it, and no job reports its state after it was adopted. The agent sends
//! the units it checks with their state ([`UnitStates`]): on start, on a
//! change and every minute. An adopted unit placed on the node that is missing
//! from the list gets its policy, which starts its checks; the others get
//! their state recorded, which `app.instance.state` alerts read.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::model::{Runtime, Service};
use forge_core::ports::InstanceObservation;
use forge_core::{DomainResult, ServerId};
use forge_proto::messages::{UnitState, UnitStates};

use crate::health_ingest::HealthIngest;

/// The start of the name of every unit Forge creates.
const OWN_UNIT: &str = "forge-app-";

/// What the node says about `app`'s unit, adopted or Forge's own; `None`
/// when it does not check it yet, or checks another unit under the
/// service's name.
fn reported<'a>(units: &'a HashMap<(&str, &str), &'a UnitState>, app: &Service) -> Option<&'a UnitState> {
    let environment = app.spec.get("environment").and_then(serde_json::Value::as_str)?;
    let seen = units.get(&(environment, app.name.as_str())).copied()?;

    app.adopted_from
        .as_deref()
        .map_or_else(|| seen.unit.starts_with(OWN_UNIT), |unit| seen.unit == unit)
        .then_some(seen)
}

impl HealthIngest {
    /// Follows one node's list of units. Never fails the heartbeat.
    pub async fn observe_units(self: &Arc<Self>, server: ServerId, states: &UnitStates) {
        if let Err(e) = self.apply_units(server, states).await {
            tracing::warn!(%server, error = %e, "recording the state of the units failed");
        }
    }

    async fn apply_units(self: &Arc<Self>, server: ServerId, states: &UnitStates) -> DomainResult<()> {
        let units: HashMap<(&str, &str), &UnitState> =
            states.units.iter().map(|u| ((u.environment.as_str(), u.service.as_str()), u)).collect();

        let mut reports = Vec::new();

        for app in self.p.services.list_server_services(server).await? {
            if app.runtime != Runtime::Systemd {
                continue;
            }

            let Some(seen) = reported(&units, &app) else {
                // Forge's own unit gets its checks with a deploy.
                if app.adopted_from.is_some() {
                    self.push(&app, server, false);
                }

                continue;
            };

            let report = InstanceObservation {
                state: Some(Runtime::Systemd.instance_state(&seen.state)),
                exit_code: None,
                at: self.p.clock.now(),
            };
            reports.push((app.id, report));
        }

        self.p.services.observe_instances(server, &reports).await
    }
}
