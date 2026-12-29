//! One log event as the API and an export show it.

use std::collections::HashMap;

use forge_core::log_level::SENT_LEVEL;
use forge_core::logs::{EventId, LogEvent, LogLevel, LogSource, LogStream};
use forge_core::model::Service;
use forge_core::{EnvironmentId, ServerId, ServiceId};
use serde::Serialize;

/// One event with the names of its service and node.
#[derive(Debug, Serialize)]
pub struct LogEventView {
    pub id: EventId,
    /// `null` for a container line that belongs to no service.
    pub service_id: Option<ServiceId>,
    /// The service's name (`null` with `service_id`).
    pub service: Option<String>,
    /// The service's environment, so services with the same name in
    /// different environments or projects can be told apart.
    pub environment_id: Option<EnvironmentId>,
    pub ts: i64,
    pub node_ts: Option<i64>,
    pub ingest_ts: i64,
    pub level: LogLevel,
    /// What the application calls the level, when that is not one of the six
    /// (`Audit`); `level` is then the nearest one.
    pub level_name: Option<String>,
    pub message: String,
    pub message_template: String,
    pub exception: Option<String>,
    pub trace_id: Option<String>,
    pub span_id: Option<String>,
    /// Eight hex digits.
    pub event_type: String,
    /// The node that sent the event, when Forge could tell (`null` otherwise).
    pub server_id: Option<ServerId>,
    /// That node's console name.
    pub node: Option<String>,
    pub properties: serde_json::Map<String, serde_json::Value>,
    /// `ingest`, `container`, `journal`, `file`, `syslog` or `gelf`.
    pub source: LogSource,
    /// Container lines: short container id, name, stack and stream.
    pub container_id: Option<String>,
    pub container_name: Option<String>,
    pub stack: Option<String>,
    pub stream: Option<LogStream>,
}

impl LogEventView {
    /// `e` with names from the services the caller may read and the nodes.
    #[must_use]
    pub fn new(mut e: LogEvent, services: &HashMap<ServiceId, Service>, nodes: &HashMap<ServerId, String>) -> Self {
        let service = e.service_id.and_then(|id| services.get(&id));

        Self {
            level_name: e.properties.remove(SENT_LEVEL).and_then(|v| v.as_str().map(str::to_owned)),
            node: e.server_id.and_then(|id| nodes.get(&id).cloned()),
            server_id: e.server_id,
            service: service.map(|s| s.name.clone()),
            environment_id: service.map(|s| s.environment_id),
            id: e.id,
            service_id: e.service_id,
            ts: e.ts.0,
            node_ts: e.node_ts.map(|t| t.0),
            ingest_ts: e.ingest_ts.0,
            level: e.level,
            message: e.message,
            message_template: e.message_template,
            exception: e.exception,
            trace_id: e.trace_id,
            span_id: e.span_id,
            event_type: format!("{:08x}", e.event_type),
            properties: e.properties,
            source: e.source,
            container_id: e.container_id,
            container_name: e.container_name,
            stack: e.stack,
            stream: e.stream,
        }
    }
}
