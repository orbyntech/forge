//! Adopted systemd units (D-186, D-298): their checks and their state.
//!
//! An adopted unit is never deployed, so no deploy tells the node to check
//! it, and no job reports its state after it was adopted. The agent sends
//! the units it checks with their state ([`UnitStates`]): on start, on a
//! change and every few minutes. A unit placed on the node that is missing
//! from the list gets its policy, which starts its checks; the others get
//! their state recorded, which `app.instance.state` alerts read.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::model::{Runtime, Service};
use forge_core::ports::InstanceObservation;
use forge_core::{DomainResult, ServerId};
use forge_proto::messages::{UnitState, UnitStates};

use crate::health_ingest::HealthIngest;

/// What the node says about `app`'s unit; `None` when it does not check it
/// yet, or checks another unit under the service's name.
fn reported<'a>(units: &'a HashMap<(&str, &str), &'a UnitState>, app: &Service, unit: &str) -> Option<&'a UnitState> {
    let environment = app.spec.get("environment").and_then(serde_json::Value::as_str)?;

    units.get(&(environment, app.name.as_str())).copied().filter(|u| u.unit == unit)
}

impl HealthIngest {
    /// Follows one node's list of adopted units. Never fails the heartbeat.
    pub async fn observe_units(self: &Arc<Self>, server: ServerId, states: &UnitStates) {
        if let Err(e) = self.apply_units(server, states).await {
            tracing::warn!(%server, error = %e, "recording the adopted units failed");
        }
    }

    async fn apply_units(self: &Arc<Self>, server: ServerId, states: &UnitStates) -> DomainResult<()> {
        let units: HashMap<(&str, &str), &UnitState> =
            states.units.iter().map(|u| ((u.environment.as_str(), u.service.as_str()), u)).collect();

        for app in self.p.services.list_server_services(server).await? {
            let Some(unit) = app.adopted_from.as_deref().filter(|_| app.runtime == Runtime::Systemd) else { continue };

            let Some(seen) = reported(&units, &app, unit) else {
                self.push(&app, server, false);
                continue;
            };

            let report = InstanceObservation {
                state: Some(Runtime::Systemd.instance_state(&seen.state)),
                exit_code: None,
                at: self.p.clock.now(),
            };
            self.p.services.observe_instance(app.id, server, &report).await?;
        }

        Ok(())
    }
}
