//! Takes unhealthy copies out of a service's endpoints (D-330), for services
//! that turned this on.
//!
//! Every [`TICK`] the loop reads what the nodes report about each copy. A
//! copy that fails a required check leaves the endpoints while another copy
//! is known to be healthy, and comes back when its checks pass. A copy
//! without a current result keeps its place: an offline agent says nothing
//! about the service. The held copies are stored first and the endpoints
//! applied after; a failed apply is tried again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_core::audit_actions::SERVICE_TRAFFIC_COPIES;
use forge_core::deploy::DeploymentRepository;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::ports::{AuditRecorder, ServiceRepository};
use forge_core::service_traffic::{CopyHealth, CopyHealthReader, HeldCopy, ServiceTraffic, ServiceTrafficRepository};
use forge_core::{Clock, DomainError, DomainResult, EntityKind, EntityRef, ServerId, ServiceId, Timestamp};
use serde::Serialize;
use tokio::sync::watch;

use crate::sites::Sites;

/// How often the copies are looked at.
pub const TICK: Duration = Duration::from_secs(10);
/// Shortest gap between two changes to one service's endpoints, so a copy
/// that flips between states does not reload the edges all the time.
pub const CHANGE_GAP_MS: i64 = 30_000;
/// The audit actor of the loop.
pub const ACTOR: &str = "system:ingress";

/// What the audit entry of a change holds.
#[derive(Debug, Serialize)]
struct Change<'a> {
    service: &'a str,
    taken_out: Vec<ServerId>,
    put_back: Vec<ServerId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Which copies stay out, given what the nodes report and what is out now.
#[must_use]
pub fn held(copies: &[(ServerId, CopyHealth)], now_held: &[HeldCopy], now: Timestamp) -> Vec<HeldCopy> {
    // Without a copy that is known to be healthy, every copy keeps its
    // requests: a failing copy may still answer some of them.
    if !copies.iter().any(|(_, h)| *h == CopyHealth::Healthy) {
        return Vec::new();
    }

    copies
        .iter()
        .filter_map(|(server, health)| {
            let before = now_held.iter().find(|h| h.server_id == *server).copied();

            match health {
                CopyHealth::Healthy => None,
                CopyHealth::Unknown => before,
                CopyHealth::Unhealthy => Some(before.unwrap_or(HeldCopy { server_id: *server, since: now })),
            }
        })
        .collect()
}

fn missing(from: &[HeldCopy], other: &[HeldCopy]) -> Vec<ServerId> {
    other.iter().filter(|o| !from.iter().any(|f| f.server_id == o.server_id)).map(|o| o.server_id).collect()
}

/// The loop and its ports.
#[derive(Debug)]
pub struct UnhealthyCopies {
    pub traffic: Arc<dyn ServiceTrafficRepository>,
    pub health: Arc<dyn CopyHealthReader>,
    pub services: Arc<dyn ServiceRepository>,
    pub deployments: Arc<dyn DeploymentRepository>,
    pub sites: Arc<Sites>,
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    /// When each service's endpoints were last changed by this loop.
    pub changed: Mutex<HashMap<ServiceId, Timestamp>>,
}

impl UnhealthyCopies {
    /// Runs until `shutdown`.
    pub async fn run(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        loop {
            tokio::select! {
                _ = shutdown.changed() => return,
                () = tokio::time::sleep(TICK) => {}
            }

            if let Err(e) = self.tick().await {
                tracing::warn!(error = %e, "looking for unhealthy copies failed; trying again");
            }
        }
    }

    /// One pass over the services that turned this on, or still hold a copy.
    pub async fn tick(&self) -> DomainResult<()> {
        for id in self.traffic.watched_services().await? {
            // One service's failure never stops the others.
            if let Err(e) = self.look_at(id).await {
                tracing::warn!(service = %id, error = %e, "following the health of a service's copies failed");
            }
        }

        Ok(())
    }

    async fn look_at(&self, id: ServiceId) -> DomainResult<()> {
        // A rollout moves the traffic itself.
        if self.deployments.active_deployment(id).await?.is_some() {
            return Ok(());
        }

        let stored = self.traffic.service_traffic(id).await?;
        let now = self.clock.now();

        let next = if stored.take_out_unhealthy {
            held(&self.health.copies(id).await?, &stored.held, now)
        } else {
            Vec::new()
        };

        if (next == stored.held && !stored.apply_pending) || !self.may_change(id, now)? {
            return Ok(());
        }

        self.apply(id, &stored, &next).await
    }

    /// Whether the last change to `id` is long enough ago; notes this one.
    fn may_change(&self, id: ServiceId, now: Timestamp) -> DomainResult<bool> {
        let mut changed = self.changed.lock().map_err(|_| DomainError::internal("traffic lock poisoned"))?;

        if changed.get(&id).is_some_and(|t| now.0 - t.0 < CHANGE_GAP_MS) {
            return Ok(false);
        }

        changed.insert(id, now);

        Ok(true)
    }

    /// Stores `next` and applies the endpoints. Not atomic: the stored rows
    /// say that the endpoints are behind until every edge took them.
    async fn apply(&self, id: ServiceId, stored: &ServiceTraffic, next: &[HeldCopy]) -> DomainResult<()> {
        let Some(app) = self.services.get_service(id).await? else { return Ok(()) };

        if next != stored.held {
            self.traffic.put_held_copies(id, next).await?;
        }

        let applied = self.sites.reapply_for_app(id).await;

        if applied.is_ok() {
            self.traffic.endpoints_applied(id).await?;
        }

        let change = Change {
            service: &app.name,
            taken_out: missing(&stored.held, next),
            put_back: missing(next, &stored.held),
            error: applied.as_ref().err().map(ToString::to_string),
        };
        let outcome = if applied.is_ok() { AuditOutcome::Success } else { AuditOutcome::Failure };
        let event = AuditEvent::new(ACTOR, SERVICE_TRAFFIC_COPIES, EntityRef::new(EntityKind::Service, id), outcome)
            .in_org(Some(app.workspace_id))
            .with_details(serde_json::to_value(&change).map_err(DomainError::internal)?);

        self.audit.record(event).await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp(1_000);

    fn out(copies: &[(ServerId, CopyHealth)], now_held: &[HeldCopy]) -> Vec<ServerId> {
        held(copies, now_held, NOW).iter().map(|h| h.server_id).collect()
    }

    #[test]
    fn an_unhealthy_copy_leaves_while_a_healthy_one_serves() {
        let (a, b) = (ServerId::new(), ServerId::new());
        let fails = [(a, CopyHealth::Healthy), (b, CopyHealth::Unhealthy)];
        assert_eq!(held(&fails, &[], NOW), [HeldCopy { server_id: b, since: NOW }]);

        let earlier = HeldCopy { server_id: b, since: Timestamp(5) };
        assert_eq!(held(&fails, &[earlier], NOW), [earlier], "keeps when it left");
        assert!(out(&[(a, CopyHealth::Healthy), (b, CopyHealth::Healthy)], &[earlier]).is_empty(), "back again");
    }

    #[test]
    fn the_last_copy_never_leaves() {
        let (a, b) = (ServerId::new(), ServerId::new());
        let was = HeldCopy { server_id: b, since: Timestamp(5) };

        assert!(out(&[(a, CopyHealth::Unhealthy)], &[]).is_empty());
        assert!(out(&[(a, CopyHealth::Unhealthy), (b, CopyHealth::Unhealthy)], &[was]).is_empty());
        assert!(out(&[(a, CopyHealth::Unknown), (b, CopyHealth::Unhealthy)], &[]).is_empty(), "nobody vouches for a");
    }

    #[test]
    fn a_copy_without_a_result_stays_as_it_was() {
        let (a, b) = (ServerId::new(), ServerId::new());
        let was = HeldCopy { server_id: b, since: Timestamp(5) };
        let copies = [(a, CopyHealth::Healthy), (b, CopyHealth::Unknown)];

        assert!(out(&copies, &[]).is_empty());
        assert_eq!(out(&copies, &[was]), [b]);
    }
}
