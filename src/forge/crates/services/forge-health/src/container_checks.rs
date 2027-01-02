//! Forge's default check of adopted containers and compose services (D-352).
//!
//! The agent checks what Forge deployed, because the deploy told it to. An
//! adopted container and a compose service never had such a deploy, but the
//! agent lists every container with its state and its image `HEALTHCHECK`
//! result, on a change and every minute. That is what the default check
//! asks, so its result comes from the list: nothing is redeployed, restarted
//! or run on the node for it.

use std::collections::HashMap;

use forge_catalog::health::Purpose;
use forge_core::model::Service;
use forge_core::observation::{
    HealthState, Observation, ObservationKey, ObservationSource, ObservedValue, ReasonCode, Subject,
};
use forge_core::service_copies::{CopiesCheck, STATE_FRESH_MS, ServiceCopies};
use forge_core::{DomainResult, EntityKind, EntityRef, ServerId, Timestamp};

use crate::app_health_status::policy_of;
use crate::health_ingest::HealthIngest;

/// The name of Forge's own check.
const DEFAULT: &str = "default";
/// Longest detail kept, in characters.
const MAX_DETAIL: usize = 256;

/// The default check of `app` as observations: liveness, and readiness
/// unless the service has readiness checks of its own.
fn observations(server: ServerId, app: &Service, seen: &ServiceCopies, now: Timestamp) -> Vec<Observation> {
    let policy = policy_of(app);

    if !policy.default_checks {
        return Vec::new();
    }

    let (state, reason, detail) = match seen.check() {
        CopiesCheck::Passing => (HealthState::Passing, None, None),
        CopiesCheck::Failing(why) => {
            let why = why.chars().take(MAX_DETAIL).collect();
            (HealthState::Failing, Some(ReasonCode::AppFailure), Some(why))
        }
        CopiesCheck::Finished => (HealthState::Disabled, None, Some("a one-off task that has finished".to_owned())),
    };

    let purposes: &[Purpose] =
        if policy.readiness.is_empty() { &[Purpose::Liveness, Purpose::Readiness] } else { &[Purpose::Liveness] };

    purposes
        .iter()
        .filter_map(|p| Subject::new(format!("health.{}.{DEFAULT}", p.as_str())).ok())
        .map(|subject| Observation {
            key: ObservationKey {
                resource: EntityRef::new(EntityKind::Service, app.id),
                server: Some(server),
                subject,
            },
            value: ObservedValue::Health(state),
            reason,
            detail: detail.clone(),
            source: ObservationSource::Probe { policy: DEFAULT.into(), check: DEFAULT.into() },
            executor: Some(server),
            generation: Some(seen.generation().chars().take(128).collect()),
            observed_at: now,
            fresh_for_ms: STATE_FRESH_MS.unsigned_abs(),
        })
        .collect()
}

impl HealthIngest {
    /// Records the default check of services whose containers a node listed.
    /// Never fails the heartbeat.
    pub async fn observe_containers(&self, server: ServerId, seen: &[ServiceCopies]) {
        if let Err(e) = self.check_containers(server, seen).await {
            tracing::warn!(%server, error = %e, "recording the containers' default checks failed");
        }
    }

    async fn check_containers(&self, server: ServerId, seen: &[ServiceCopies]) -> DomainResult<()> {
        let ids: Vec<_> = seen.iter().map(|s| s.service).collect();

        if ids.is_empty() {
            return Ok(());
        }

        let apps: HashMap<_, _> = self.p.services.get_services(&ids).await?.into_iter().map(|a| (a.id, a)).collect();
        let now = self.p.clock.now();
        let all: Vec<Observation> = seen
            .iter()
            .filter_map(|s| apps.get(&s.service).map(|app| observations(server, app, s, now)))
            .flatten()
            .collect();

        for part in all.chunks(self.p.recorder.max_batch()) {
            self.p.recorder.record_from_agent(server, part.to_vec()).await?;
        }

        Ok(())
    }
}
