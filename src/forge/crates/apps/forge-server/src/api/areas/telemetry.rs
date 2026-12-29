//! The telemetry area's state: service logs and their ingest, saved log
//! filters, node and container metrics, and the analytics settings.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_core::Clock;
use forge_core::analytics::AnalyticsReader;

use crate::agent_hub::CommandQueue;
use crate::api::NodeJobRunner;
use crate::state::AppState;
use forge_telemetry::analytics_control::AnalyticsControl;
use forge_telemetry::analytics_queries::AnalyticsQueries;
use forge_telemetry::container_telemetry::ContainerTelemetry;
use forge_telemetry::log_signals::LogSignalService;
use forge_telemetry::logs::Logs;
use forge_telemetry::metrics::Telemetry;
use forge_telemetry::telemetry_nodes::TelemetryNodes;

/// What the telemetry handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct TelemetryState(Arc<TelemetryArea>);

/// The telemetry area. It holds no store: its services take ports
/// (`forge-telemetry`), and the agent hub only wakes a node's agent.
#[derive(Debug)]
pub struct TelemetryArea {
    pub clock: Arc<dyn Clock>,
    /// Wakes a node's agent so it reports at the faster pace now.
    pub hub: Arc<CommandQueue>,
    /// Runs the connectivity probe on a node as a job.
    pub node_jobs: NodeJobRunner,
    /// Latest node metrics, probes and volumes in memory.
    pub telemetry: Arc<Telemetry>,
    pub analytics: Arc<dyn AnalyticsReader>,
    /// Service logs: ingest keys and the log console (D-128).
    pub logs: Arc<Logs>,
    /// Hands new and revoked ingest keys to the nodes.
    pub analytics_maps: Arc<forge_telemetry::analytics_worker::MapsPublisher>,
    /// Per-user saved log filters (signals).
    pub log_signals: Arc<LogSignalService>,
    /// Logs and metrics of every Docker container on the nodes.
    pub container_telemetry: Arc<ContainerTelemetry>,
    /// Analytics settings changed at runtime (D-136).
    pub analytics_control: Arc<AnalyticsControl>,
    /// The analytics store for administrators: figures, SQL, saved queries (D-297).
    pub analytics_queries: Arc<AnalyticsQueries>,
    /// The nodes the handlers read, and the peers of a connectivity check.
    pub nodes: Arc<TelemetryNodes>,
    /// Containers of many nodes at once (`GET /docker/containers`).
    pub fleet_containers: forge_nodes::fleet_containers::FleetContainers,
    /// CPU and memory averaged across nodes (`GET /metrics/history`).
    pub fleet_metrics: forge_telemetry::fleet::FleetMetrics,
    /// Names of environments and projects, for log searches that use them.
    pub environments: forge_nodes::environments::Environments,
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
