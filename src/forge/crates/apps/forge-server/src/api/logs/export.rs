//! `GET /api/v1/logs/export`: the events of a search as a file (D-348).

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use forge_core::log_filter::PlaceKind;
use forge_core::{EntityKind, EntityRef, ServiceId};
use forge_telemetry::log_export::{AUDIT_EXPORT, ExportNames, LogExport, LogFileFormat, MAX_EXPORT_EVENTS};
use serde::Serialize;

use super::app_ref;
use super::query::{LogsQuery, build_query, places};
use crate::api::areas::TelemetryState;
use crate::api::files::disposition;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// Most characters of the search kept in the audit record.
const AUDIT_SEARCH_CHARS: usize = 2_000;

/// What was exported, for the audit record.
#[derive(Debug, Serialize)]
struct ExportAudit<'a> {
    format: LogFileFormat,
    /// The services named; every one the caller may read when empty.
    services: &'a [ServiceId],
    search: Option<String>,
    from: Option<i64>,
    to: Option<i64>,
    limit: u32,
}

/// `GET /api/v1/logs/export`: the newest events that the filters of
/// `GET /logs` select, up to 100,000, as CSV or JSON lines.
pub async fn export(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Response> {
    let format = q.format.unwrap_or(LogFileFormat::Csv);
    let limit = q.limit.unwrap_or(MAX_EXPORT_EVENTS).clamp(1, MAX_EXPORT_EVENTS);
    let (query, services) = build_query(&state, &caller, &q).await?;
    let everything = [PlaceKind::Service, PlaceKind::Environment, PlaceKind::Project, PlaceKind::Node];
    let places = places(&state, &services, &everything).await?;

    let named: &[ServiceId] = if q.names_services() { &query.services } else { &[] };
    let target = match named {
        [one] => app_ref(*one),
        _ => EntityRef::new(EntityKind::Workspace, ws),
    };

    let details = ExportAudit {
        format,
        services: named,
        search: q.q.as_deref().map(|s| s.chars().take(AUDIT_SEARCH_CHARS).collect()),
        from: q.from,
        to: q.to,
        limit,
    };
    let details = serde_json::to_value(details).map_err(ApiError::internal)?;

    let mut export = LogExport::new(state.analytics.clone(), query, ExportNames::new(services, places), format, limit);

    // The first page is read before the answer starts, so a refusal is an
    // error and not a file cut short.
    let first = match export.next_chunk().await {
        Ok(chunk) => chunk,
        Err(e) => {
            caller.audit_failed(AUDIT_EXPORT, &target, Some(ws), details, &e.to_string()).await;
            return Err(e.into());
        }
    };

    caller.audit(AUDIT_EXPORT, &target, Some(ws), details).await;

    let stream = futures::stream::unfold(Some((first, export)), next_chunk);

    // Fused: a consumer that polls again after the end gets None.
    let mut out = Body::from_stream(futures::StreamExt::fuse(stream)).into_response();
    let h = out.headers_mut();
    let name = format!("forge-logs-{}.{}", state.clock.now().0, format.extension());
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(format.content_type()));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_DISPOSITION, disposition(&name));

    Ok(out)
}

/// The text to send next and the rest of the export.
type Rest = Option<(Option<String>, LogExport)>;

async fn next_chunk(rest: Rest) -> Option<(std::io::Result<Bytes>, Rest)> {
    let (ready, mut export) = rest?;
    let chunk = ready?;

    match export.next_chunk().await {
        Ok(next) => Some((Ok(Bytes::from(chunk)), Some((next, export)))),
        // The status line is sent already: end the download with an error,
        // so the client sees it cut short.
        Err(e) => {
            tracing::warn!(error = %e, "log export stopped");
            Some((Err(std::io::Error::other(e.to_string())), None))
        }
    }
}
