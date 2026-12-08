//! The health and alerting area's state: alert rules and alarms,
//! notification channels and policies, silences, observations and service
//! health checks.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_alerts::alarms::Alarms;
use forge_alerts::notify::Notifier;
use forge_alerts::rules::AlertRules;
use forge_core::observation::ObservationQuery;

use crate::health_ingest::HealthIngest;
use crate::health_secrets::HealthSecrets;
use crate::platform::Platform;
use crate::state::AppState;

/// What the health and alerting handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct HealthState(Arc<HealthArea>);

/// The health and alerting area. Dereferences to the shared [`Platform`],
/// whose store access ends when the area moves into `forge-health` and
/// `forge-alerts` (S8).
#[derive(Debug)]
pub struct HealthArea {
    pub platform: Arc<Platform>,
    /// Alarm notifications: channels, policies and delivery (D-110), and
    /// silences (`notifier.silences`, D-112).
    pub notifier: Notifier,
    /// Alert rules: checks, revisions (D-087).
    pub rules: Arc<AlertRules>,
    /// Alarms as operators handle them.
    pub alarms: Arc<Alarms>,
    /// The stored observations (D-085).
    pub observations: Arc<dyn ObservationQuery>,
    /// Health check reports in, health policies out to the nodes (D-085).
    pub ingest: Arc<HealthIngest>,
    /// Vault-backed header values for health checks, handed to nodes (D-111).
    pub health_secrets: Arc<HealthSecrets>,
}

impl HealthState {
    /// Wraps the area.
    pub fn new(area: HealthArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for HealthState {
    type Target = HealthArea;

    fn deref(&self) -> &HealthArea {
        &self.0
    }
}

impl Deref for HealthArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for HealthState {
    fn from_ref(state: &AppState) -> Self {
        state.health_area.clone()
    }
}
