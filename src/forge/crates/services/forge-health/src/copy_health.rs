//! The health of each copy of a service, for the endpoints (D-330).

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::observation::ObservationQuery;
use forge_core::ports::ServiceRepository;
use forge_core::service_traffic::{CopyHealth, CopyHealthReader};
use forge_core::{Clock, DomainResult, ServerId, ServiceId};

use crate::InstanceStatus;
use crate::app_health_status::{instances, policy_of};

/// Reads [`CopyHealth`] from the stored check results.
#[derive(Debug)]
pub struct CopyHealthService {
    pub observations: Arc<dyn ObservationQuery>,
    pub services: Arc<dyn ServiceRepository>,
    pub clock: Arc<dyn Clock>,
}

#[async_trait]
impl CopyHealthReader for CopyHealthService {
    async fn copies(&self, service: ServiceId) -> DomainResult<Vec<(ServerId, CopyHealth)>> {
        let Some(app) = self.services.get_service(service).await? else { return Ok(Vec::new()) };
        let policy = policy_of(&app);
        let rows =
            instances(self.observations.as_ref(), self.services.as_ref(), self.clock.now(), &app, &policy).await?;

        Ok(rows.into_iter().map(|r| (r.server_id, health(r.status))).collect())
    }
}

/// A degraded copy passes everything required, so it serves.
fn health(status: InstanceStatus) -> CopyHealth {
    match status {
        InstanceStatus::Healthy | InstanceStatus::Degraded => CopyHealth::Healthy,
        InstanceStatus::Unhealthy => CopyHealth::Unhealthy,
        _ => CopyHealth::Unknown,
    }
}
