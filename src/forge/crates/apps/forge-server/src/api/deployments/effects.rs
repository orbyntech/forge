//! What a rollout changes outside its job, done by the areas the API holds.

use std::sync::Arc;

use async_trait::async_trait;
use forge_catalog::deploy as cat;
use forge_core::deploy::DeploymentRepository;
use forge_core::ports::ServiceRepository;
use forge_core::{DomainResult, ServerId, ServiceId, Timestamp};
use forge_ingress::sites::{EdgeCheck, EdgeFinding};

use crate::app_state::WeakAppState;
use crate::deploy::{RolloutEffects, TrafficSample};
use crate::state::AppState;

/// What a rollout changes outside its job, through the flows the API owns:
/// endpoints (re-applied as whoever applied them last), health policies and
/// the edges' traffic figures. Holds the services weakly (they hold the job).
#[derive(Debug)]
pub struct ApiEffects(pub WeakAppState);

impl ApiEffects {
    fn state(&self) -> DomainResult<AppState> {
        self.0.upgrade().ok_or_else(|| forge_core::DomainError::Internal("the control plane is stopping".into()))
    }
}

#[async_trait]
impl RolloutEffects for ApiEffects {
    async fn reapply_endpoints(&self, app: ServiceId) -> DomainResult<Vec<String>> {
        self.state()?.ingress.sites.reapply_for_app(app).await
    }

    async fn check_edges(&self, app: ServiceId, check: EdgeCheck<'_>) -> DomainResult<Vec<EdgeFinding>> {
        self.state()?.ingress.sites.check_edges(app, check).await
    }

    async fn push_health(&self, app: ServiceId, server: ServerId) {
        let Ok(state) = self.state() else { return };
        match state.store.get_service(app).await {
            Ok(Some(a)) => state.health_area.ingest.push(&a, server, true),
            Ok(None) => {}
            Err(e) => tracing::warn!(%app, error = %e, "reading the service for its health policy failed"),
        }
    }

    async fn traffic(&self, app: ServiceId, copies: &[cat::Target], since: Timestamp) -> DomainResult<TrafficSample> {
        let state = self.state()?;
        let resolver = forge_ingress::routing::Resolver::new(&state.ingress.routing)
            .await
            .map_err(|e| forge_core::DomainError::Internal(crate::error::ApiError::from(e).message))?;
        let slots = state.store.list_slots(app).await?;
        let mut wanted = std::collections::HashSet::new();

        for c in copies {
            let Ok(server) = c.server_id.parse::<ServerId>() else { continue };
            let name = cat::Slot::name(c.slot);
            let Some(row) = slots.iter().find(|s| s.server_id == server && s.slot == name) else { continue };

            for port in forge_core::deploy::port_map(row).values() {
                for host in resolver.addresses_of(&c.server_id) {
                    wanted.insert(if host.contains(':') {
                        format!("[{host}]:{port}")
                    } else {
                        format!("{host}:{port}")
                    });
                }
            }
        }

        let mut out = TrafficSample::default();

        for (_, report) in state.telemetry.traffic(since.0) {
            for site in report.sites {
                for u in site.upstreams.iter().filter(|u| wanted.contains(&u.address)) {
                    out.requests += u.requests;
                    out.errors += u.errors;

                    if u.p95_ms > 0 {
                        out.p95_ms = Some(out.p95_ms.unwrap_or(0).max(u.p95_ms));
                    }
                }
            }
        }

        Ok(out)
    }
}

/// The effects for `state` (wired in `state.rs`).
#[must_use]
pub fn effects(state: &AppState) -> Arc<dyn RolloutEffects> {
    Arc::new(ApiEffects(state.downgrade()))
}
