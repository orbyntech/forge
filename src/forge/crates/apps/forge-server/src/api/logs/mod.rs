//! Service logs (D-128).
//!
//! - `POST /api/events/raw`: Seq-compatible ingest. CLEF lines (`?clef`)
//!   or `{"Events":[...]}`; the key is the `X-Seq-ApiKey` header.
//! - `GET  /api/v1/logs`: events newest first, paged with `before` /
//!   `after` cursors. `log.read` on each service; container lines that
//!   belong to no service need `view` on their node.
//! - `GET  /api/v1/logs/histogram`: counts per level over a window.
//! - `GET  /api/v1/logs/properties`: property names and values to search for.
//! - `GET  /api/v1/logs/values`: the most frequent values of one name.
//! - `GET  /api/v1/logs/export`: the events of a search as a file.
//! - `GET|POST /api/v1/services/{id}/log-keys`, `DELETE
//!   /api/v1/log-keys/{id}`: ingest keys. `log.manage`, audited.
//! - `POST /api/v1/logs/purge`: deletes stored events (issue #93), never
//!   the audit log, which lives in the control-plane database.
//!   `log.manage` on the service, or `analytics.configure` for the whole
//!   store; an MFA-verified session; audited.

mod export;
mod ingest;
mod keys;
mod query;
mod values;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use forge_core::analytics::Histogram;
use forge_core::log_filter::{PropertyFacet, ValueCount, facets};
use forge_core::log_level::SENT_LEVEL;
use forge_core::logs::LogPage;
use forge_core::{Action, EntityKind, EntityRef, ServiceId, Timestamp};
use forge_telemetry::log_view::LogEventView;
use forge_telemetry::logs::LogsError;
use serde::Serialize;
use serde_json::json;

use self::export::export;
use self::keys::{create_key, list_keys, revoke_key};
use self::query::build_query;
use self::values::values;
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
        .route("/logs/values", get(values))
        .route("/logs/export", get(export))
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
    let events = events.into_iter().map(|e| LogEventView::new(e, &names, &node_names)).collect();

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
