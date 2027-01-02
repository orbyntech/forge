//! `app.deploy.status`: how the last deployment of each service stands.
//!
//! Every instance has a status of its own, per node. A release rollout that
//! starts the new copy next to the old one leaves that status `deployed` when
//! it fails, because the old copy serves on, so the service has a series
//! too: how its newest rollout ended (D-360). A copy that failed in that
//! rollout is left out then, so one failed deployment is one alarm.

use std::collections::HashMap;

use forge_core::alerts::NewestRollout;
use forge_core::deploy::DeploymentState;
use forge_core::model::{InstanceStatus, ServiceInstance};
use forge_core::{EntityKind, EntityRef, ServiceId};

use crate::SeriesSample;
use crate::alerting::{Pass, state_value};

/// The rollout's state in the words of an instance's status.
fn status(r: &NewestRollout) -> InstanceStatus {
    match r.state {
        _ if r.replaced => InstanceStatus::Deployed,
        DeploymentState::Failed | DeploymentState::RolledBack => InstanceStatus::Failed,
        s if s.active() => InstanceStatus::Deploying,
        // Somebody stopped it: what ran before is what they want.
        _ => InstanceStatus::Deployed,
    }
}

/// Whether `i` failed in the rollout `r`, which has a series of its own. A
/// later failure, such as a rollback that did not work, is the copy's.
fn failed_in(i: &ServiceInstance, r: &NewestRollout) -> bool {
    i.status == InstanceStatus::Failed
        && status(r) != InstanceStatus::Deployed
        && i.updated_at >= r.started_at
        && r.finished_at.is_none_or(|end| i.updated_at <= end)
}

/// One series per instance, and one per service with a release rollout.
pub(crate) fn deploy_samples(instances: &[ServiceInstance], rollouts: &[NewestRollout], p: Pass) -> Vec<SeriesSample> {
    let newest: HashMap<ServiceId, &NewestRollout> = rollouts.iter().map(|r| (r.service, r)).collect();
    let of = |id: ServiceId| EntityRef::new(EntityKind::Service, id);

    let copies = instances
        .iter()
        .filter(|i| !newest.get(&i.service_id).is_some_and(|r| failed_in(i, r)))
        .map(|i| p.sample(of(i.service_id), Some(i.server_id), state_value(Some(i.status.as_str()))));
    let services = rollouts.iter().map(|r| p.sample(of(r.service), None, state_value(Some(status(r).as_str()))));

    copies.chain(services).collect()
}

#[cfg(test)]
mod tests;
