//! Service logs (D-128).
//!
//! - `POST /api/events/raw`: Seq-compatible ingest. CLEF lines (`?clef`)
//!   or `{"Events":[...]}`; the key is the `X-Seq-ApiKey` header.
//! - `GET  /api/v1/logs`: events newest first, paged with `before` /
//!   `after` cursors. `log.read` on each service; container lines that
//!   belong to no service need `view` on their node.
//! - `GET  /api/v1/logs/histogram`: counts per level over a window.
//! - `GET  /api/v1/logs/properties`: property names and values to search for.
//! - `GET|POST /api/v1/services/{id}/log-keys`, `DELETE
//!   /api/v1/log-keys/{id}`: ingest keys. `log.manage`, audited.
//! - `POST /api/v1/logs/purge`: deletes stored events (issue #93), never
//!   the audit log, which lives in the control-plane database.
//!   `log.manage` on the service, or `analytics.configure` for the whole
//!   store; an MFA-verified session; audited.

mod ingest;
mod keys;
mod query;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use forge_core::analytics::Histogram;
use forge_core::log_filter::{PropertyFacet, ValueCount, facets};
use forge_core::log_level::SENT_LEVEL;
use forge_core::logs::{LogLevel, LogPage, LogSource, LogStream};
use forge_core::{Action, EntityKind, EntityRef, ServiceId, Timestamp};
use forge_telemetry::logs::LogsError;
use serde::Serialize;
use serde_json::json;

use self::keys::{create_key, list_keys, revoke_key};
use self::query::build_query;
use crate::api::areas::TelemetryState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub use self::ingest::{ingest, ingest_bulk, ingest_index_bulk, ingest_loki, ingest_ndjson, ingest_otlp};
pub use self::keys::{RevealedKey, reveal_key};
pub use self::query::LogsQuery;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/logs", get(events))
        .route("/logs/histogram", get(histogram))
        .route("/logs/properties", get(properties))
        .route("/logs/purge", post(purge))
        .route("/services/{id}/log-keys", get(list_keys).post(create_key))
        .route("/log-keys/{id}", delete(revoke_key))
        .route("/log-keys/{id}/reveal", post(reveal_key))
}

fn app_ref(id: ServiceId) -> EntityRef {
    EntityRef::new(EntityKind::Service, id)
}

fn logs_error(e: LogsError) -> ApiError {
    match e {
        LogsError::BadKey => ApiError::new(
            StatusCode::UNAUTHORIZED,
            crate::error_codes::INVALID_API_KEY,
            "the log ingest key is missing or revoked",
        ),
        LogsError::Analytics(e) => e.into(),
        LogsError::Invalid(m) => ApiError::bad_request(m),
        LogsError::Domain(e) => e.into(),
    }
}

/// One event as the console shows it.
#[derive(Debug, Serialize)]
pub struct LogEventView {
    pub id: forge_core::logs::EventId,
    /// `null` for a container line that belongs to no service.
    pub service_id: Option<ServiceId>,
    /// The service's name (`null` with `service_id`).
    pub service: Option<String>,
    /// The service's environment, so services with the same name in
    /// different environments or projects can be told apart.
    pub environment_id: Option<forge_core::EnvironmentId>,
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
    pub server_id: Option<forge_core::ServerId>,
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

#[derive(Debug, Serialize)]
pub struct LogPageView {
    /// Newest first.
    pub events: Vec<LogEventView>,
    /// Pass as `before` for older events; `null` at the end of the log.
    pub next: Option<String>,
    /// Pass as `after` for events newer than this page.
    pub newest: Option<String>,
}

/// `GET /api/v1/logs`
pub async fn events(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<LogPageView>> {
    let (query, names) = build_query(&state, &caller, &q).await?;
    let events = state.analytics.query_logs(&query).await?;
    let full = u32::try_from(events.len()).unwrap_or(u32::MAX) >= query.limit;

    let next = match query.page {
        LogPage::Older(_) if full => events.last().map(|e| e.cursor().to_string()),
        _ => None,
    };

    let newest = events.first().map(|e| e.cursor().to_string()).or_else(|| match query.page {
        // An empty tail keeps the caller's position.
        LogPage::Newer(c) => Some(c.to_string()),
        LogPage::Older(_) => None,
    });
    let mut nodes: Vec<forge_core::ServerId> = events.iter().filter_map(|e| e.server_id).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let node_names = state.logs.node_names(&nodes).await;
    let events = events
        .into_iter()
        .map(|mut e| LogEventView {
            level_name: e.properties.remove(SENT_LEVEL).and_then(|v| v.as_str().map(str::to_owned)),
            node: e.server_id.and_then(|id| node_names.get(&id).cloned()),
            server_id: e.server_id,
            service: e.service_id.and_then(|id| names.get(&id).map(|l| l.name.clone())),
            environment_id: e.service_id.and_then(|id| names.get(&id).map(|l| l.environment_id)),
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
        })
        .collect();

    Ok(Json(LogPageView { events, next, newest }))
}

/// `GET /api/v1/logs/histogram`
pub async fn histogram(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<Histogram>> {
    let (query, _) = build_query(&state, &caller, &q).await?;
    Ok(Json(state.analytics.log_histogram(&query).await?))
}

/// Events read for [`properties`].
const PROPERTIES_SAMPLE: u32 = 500;

/// The properties of recent events.
#[derive(Debug, Serialize)]
pub struct LogPropertiesView {
    /// The newest events that were read for this.
    pub events: usize,
    /// Level names of the applications' own, most frequent first.
    pub levels: Vec<ValueCount>,
    /// Most frequent first, each with its most frequent values.
    pub properties: Vec<PropertyFacet>,
}

/// `GET /api/v1/logs/properties`: which properties the newest matching
/// events have, for suggestions while typing. It takes the filters of
/// `GET /logs`, ignores the search text, and reads what that would show.
pub async fn properties(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(mut q): Query<LogsQuery>,
) -> ApiResult<Json<LogPropertiesView>> {
    (q.q, q.limit) = (None, Some(PROPERTIES_SAMPLE));
    let (query, _) = build_query(&state, &caller, &q).await?;
    let events = state.analytics.query_logs(&query).await?;

    let (levels, properties): (Vec<_>, Vec<_>) = facets(&events).into_iter().partition(|f| f.name == SENT_LEVEL);
    let levels = levels.into_iter().flat_map(|f| f.values).collect();

    Ok(Json(LogPropertiesView { events: events.len(), levels, properties }))
}

/// Audit action of [`purge`].
pub const AUDIT_PURGE: &str = "logs.purge";

/// What a purge deleted.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Purged {
    pub deleted: u64,
}

/// `POST /api/v1/logs/purge`: deletes stored log events. One service needs
/// `log.manage` on it; the whole store needs `analytics.configure` on the
/// platform. Either way an MFA-verified session, since nothing brings the
/// events back.
pub async fn purge(
    State(state): State<TelemetryState>,
    caller: Caller,
    Json(input): Json<forge_api_types::log::PurgeInput>,
) -> ApiResult<Json<Purged>> {
    let (target, workspace, service) = match input.service_id {
        Some(id) => {
            let app = state.logs.services(Some(id)).await.map_err(logs_error)?.into_iter().next();
            let app = app.ok_or_else(|| ApiError::not_found("service not found"))?;
            caller.authorize(Action::LogManage, app_ref(id)).await?;

            (app_ref(id), Some(app.workspace_id), Some(app.name))
        }
        None if !input.all => {
            return Err(ApiError::bad_request(
                "name a service (service_id), or set `all` to purge every stored log event",
            ));
        }
        None => {
            caller.authorize(Action::AnalyticsConfigure, EntityRef::platform()).await?;

            (EntityRef::platform(), None, None)
        }
    };

    caller.require_mfa(AUDIT_PURGE, &target).await?;

    let p = forge_core::analytics::LogPurge { service: input.service_id, before: input.before.map(Timestamp) };
    let deleted = state.analytics.purge_logs(p).await?;
    caller
        .audit(
            AUDIT_PURGE,
            &target,
            workspace,
            json!({ "service": service, "before": input.before, "deleted": deleted }),
        )
        .await;

    Ok(Json(Purged { deleted }))
}
