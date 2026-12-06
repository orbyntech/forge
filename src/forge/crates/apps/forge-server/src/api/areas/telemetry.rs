//! The telemetry area's state: service logs and their ingest, saved log
//! filters, node and container metrics, and the analytics settings.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_core::Clock;
use forge_core::analytics::AnalyticsReader;
use forge_store::Store;

use crate::agent_hub::CommandQueue;
use crate::analytics_control::AnalyticsControl;
use crate::config::ServerConfig;
use crate::container_telemetry::ContainerTelemetry;
use crate::log_signals::LogSignalService;
use crate::logs::Logs;
use crate::metrics::Telemetry;
use crate::state::AppState;

/// What the telemetry handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct TelemetryState(Arc<TelemetryArea>);

/// The telemetry area.
#[derive(Debug)]
pub struct TelemetryArea {
    pub config: ServerConfig,
    /// Store access ends when the area moves into `forge-telemetry` (S6).
    pub store: Store,
    pub clock: Arc<dyn Clock>,
    /// Wakes a node's agent so it reports at once. Not yet behind a port.
    pub hub: Arc<CommandQueue>,
    /// Latest node metrics, probes and volumes in memory.
    pub telemetry: Arc<Telemetry>,
    pub analytics: Arc<dyn AnalyticsReader>,
    /// Service logs: ingest keys and the log console (D-128).
    pub logs: Arc<Logs>,
    /// Per-user saved log filters (signals).
    pub log_signals: Arc<LogSignalService>,
    /// Logs and metrics of every Docker container on the nodes.
    pub container_telemetry: Arc<ContainerTelemetry>,
    /// Analytics settings changed at runtime (D-136).
    pub analytics_control: Arc<AnalyticsControl>,
}

impl TelemetryState {
    /// Wraps the area.
    pub fn new(area: TelemetryArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for TelemetryState {
    type Target = TelemetryArea;

    fn deref(&self) -> &TelemetryArea {
        &self.0
    }
}

impl FromRef<AppState> for TelemetryState {
    fn from_ref(state: &AppState) -> Self {
        state.telemetry_area.clone()
    }
}
