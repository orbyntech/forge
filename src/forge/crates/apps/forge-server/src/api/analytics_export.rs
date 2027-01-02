//! `GET /api/v1/analytics/logs/export`: stored log events as a text, TSV or
//! Parquet file (D-297).
//!
//! The engine writes the file and it is passed on in small chunks, so an
//! export takes the same little memory whatever its size. Needs
//! `analytics.query` on the workspace and an MFA-verified session, like a
//! statement that reads the same rows.

use axum::body::{Body, Bytes};
use axum::extract::{Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_core::ServiceId;
use forge_core::analytics_sql::{ExportChunks, ExportFormat, ExportScope};
use forge_telemetry::analytics_queries::AUDIT_LOGS_EXPORT;
use serde::{Deserialize, Serialize};

use super::analytics_queries::{details, guard};
use crate::api::areas::TelemetryState;
use crate::api::files::disposition;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// Longest file name taken from the caller, in characters.
const MAX_NAME_CHARS: usize = 100;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportQuery {
    /// `txt`, `tsv` or `parquet`.
    #[schemars(with = "String")]
    pub format: ExportFormat,
    /// A service id, or `none` for the events of no service; every event
    /// when absent.
    pub service: Option<String>,
    /// File name without its extension (default `forge-logs`).
    pub name: Option<String>,
    /// Only checks that the caller may export; answers 204.
    #[serde(default)]
    pub check: bool,
}

#[derive(Debug, Serialize)]
struct ExportAudit {
    format: ExportFormat,
    scope: ExportScope,
}

fn scope(service: Option<&str>) -> ApiResult<ExportScope> {
    match service {
        None => Ok(ExportScope::All),
        Some("none") => Ok(ExportScope::NoService),
        Some(id) => id
            .parse::<ServiceId>()
            .map(ExportScope::Service)
            .map_err(|_| ApiError::bad_request("service must be a service id or `none`")),
    }
}

/// `<name>.<extension>`, with what a file name may not hold replaced.
fn file_name(name: Option<&str>, format: ExportFormat) -> String {
    let name: String = name
        .unwrap_or("")
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim_matches(['.', '-']);
    let name = if name.is_empty() { "forge-logs" } else { name };

    format!("{name}.{}", format.extension())
}

/// `GET /api/v1/analytics/logs/export`: stored log events as a file.
pub async fn export(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Query(q): Query<ExportQuery>,
) -> ApiResult<Response> {
    let target = guard(&caller, ws).await?;
    caller.require_mfa(AUDIT_LOGS_EXPORT, &target).await?;
    let scope = scope(q.service.as_deref())?;

    // A download link cannot ask for a step-up, so the console asks first.
    if q.check {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }

    let audit = details(&ExportAudit { format: q.format, scope })?;

    let chunks = match state.analytics_queries.export_logs(scope, q.format).await {
        Ok(c) => c,
        Err(e) => {
            caller.audit_failed(AUDIT_LOGS_EXPORT, &target, Some(ws), audit, &e.to_string()).await;
            return Err(e.into());
        }
    };

    caller.audit(AUDIT_LOGS_EXPORT, &target, Some(ws), audit).await;

    let stream = futures::stream::unfold(Some(chunks), next_chunk);

    // Fused: a consumer that polls again after the end gets None.
    let mut out = Body::from_stream(futures::StreamExt::fuse(stream)).into_response();
    let h = out.headers_mut();

    // Not a text type: the server would spend its time compressing it.
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_DISPOSITION, disposition(&file_name(q.name.as_deref(), q.format)));

    Ok(out)
}

type Chunks = Option<Box<dyn ExportChunks>>;

async fn next_chunk(chunks: Chunks) -> Option<(std::io::Result<Bytes>, Chunks)> {
    let mut chunks = chunks?;

    match chunks.next_chunk().await {
        Ok(Some(bytes)) => Some((Ok(Bytes::from(bytes)), Some(chunks))),
        Ok(None) => None,
        // The status line is sent already: end the download with an error,
        // so the client sees it cut short.
        Err(e) => {
            tracing::warn!(error = %e, "log export stopped");
            Some((Err(std::io::Error::other(e.to_string())), None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name(None, ExportFormat::Txt), "forge-logs.txt");
        assert_eq!(file_name(Some("shop prod/api"), ExportFormat::Tsv), "shop-prod-api.tsv");
        assert_eq!(file_name(Some("../.."), ExportFormat::Parquet), "forge-logs.parquet");
    }

    #[test]
    fn a_service_is_an_id_or_none() {
        let id = ServiceId::new();
        assert_eq!(scope(None).unwrap(), ExportScope::All);
        assert_eq!(scope(Some("none")).unwrap(), ExportScope::NoService);
        assert_eq!(scope(Some(&id.to_string())).unwrap(), ExportScope::Service(id));
        assert!(scope(Some("' OR 1=1")).is_err());
    }
}
