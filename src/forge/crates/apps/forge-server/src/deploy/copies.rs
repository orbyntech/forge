//! The copies a rollout keeps on each node, for lists of services.

use std::collections::HashMap;

use forge_core::deploy::{DeploymentRepository, SlotRecord};
use forge_core::{DomainError, DomainResult, ServiceId};

use super::DeployService;

/// [`DeployService::refuse_during_rollout`], for the job that deploys in place.
pub(crate) async fn refuse_during_rollout(deploys: &dyn DeploymentRepository, service: ServiceId) -> DomainResult<()> {
    if deploys.active_deployment(service).await?.is_none() {
        return Ok(());
    }

    Err(DomainError::Conflict("a rollout of this service is running; wait until it finishes, or abort it first".into()))
}

impl DeployService {
    /// The copies of one service.
    pub async fn copies(&self, service: ServiceId) -> DomainResult<Vec<SlotRecord>> {
        self.deploys.list_slots(service).await
    }

    /// Refuses with `Conflict` while a rollout of `service` runs: replacing
    /// or removing a copy underneath it would take down the one that serves.
    pub async fn refuse_during_rollout(&self, service: ServiceId) -> DomainResult<()> {
        refuse_during_rollout(self.deploys.as_ref(), service).await
    }

    /// The copies of `services`, by service; one without a rollout has none.
    pub async fn copies_of(&self, services: &[ServiceId]) -> DomainResult<HashMap<ServiceId, Vec<SlotRecord>>> {
        let mut out: HashMap<ServiceId, Vec<SlotRecord>> = HashMap::new();

        for s in self.deploys.list_slots_of(services).await? {
            out.entry(s.service_id).or_default().push(s);
        }

        Ok(out)
    }
}
