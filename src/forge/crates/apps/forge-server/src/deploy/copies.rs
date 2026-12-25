//! The copies a rollout keeps on each node, for lists of services.

use std::collections::HashMap;

use forge_core::deploy::{DeploymentRepository, SlotRecord};
use forge_core::{DomainResult, ServiceId};

use super::DeployService;

impl DeployService {
    /// The copies of `services`, by service; one without a rollout has none.
    pub async fn copies_of(&self, services: &[ServiceId]) -> DomainResult<HashMap<ServiceId, Vec<SlotRecord>>> {
        let mut out: HashMap<ServiceId, Vec<SlotRecord>> = HashMap::new();

        for s in self.deploys.list_slots_of(services).await? {
            out.entry(s.service_id).or_default().push(s);
        }

        Ok(out)
    }
}
