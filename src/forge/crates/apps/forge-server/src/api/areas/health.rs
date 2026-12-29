//! The health and alerting area's state: alert rules and alarms,
//! notification channels and policies, silences, observations and service
//! health checks.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_alerts::alarms::Alarms;
use forge_alerts::notify::Notifier;
use forge_alerts::rules::AlertRules;
use forge_core::Clock;
use forge_core::observation::ObservationQuery;
use forge_core::ports::ServiceRepository;

use crate::api::vault::VaultUse;
use crate::state::AppState;
use forge_health::health_checks::HealthChecks;
use forge_health::health_ingest::HealthIngest;
use forge_health::health_secrets::HealthSecrets;

/// What the health and alerting handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct HealthState(Arc<HealthArea>);

/// The health and alerting area. It holds no store: its services take
/// ports (`forge-health`, `forge-alerts`).
#[derive(Debug)]
pub struct HealthArea {
    pub clock: Arc<dyn Clock>,
    /// The services whose health checks are read and changed.
    pub services: Arc<dyn ServiceRepository>,
    /// Health check results, warnings and the probe target rule.
    pub checks: Arc<HealthChecks>,
    /// The vault item checks for health headers and channel secrets.
    pub vault_use: VaultUse,
    /// Alarm notifications: channels, policies and delivery (D-110), and
    /// silences (`notifier.silences`, D-112).
    pub notifier: Notifier,
    /// Alert rules: checks, revisions (D-087).
    pub rules: Arc<AlertRules>,
    /// How much of its scope a rule sees now (D-352).
    pub coverage: forge_alerts::coverage::RuleCoverage,
    /// Alarms as operators handle them.
    pub alarms: Arc<Alarms>,
    /// Alarm and delivery counts for the alerts overview.
    pub stats: Arc<forge_alerts::stats::AlertStats>,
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

impl FromRef<AppState> for HealthState {
    fn from_ref(state: &AppState) -> Self {
        state.health_area.clone()
    }
}
