//! The ingest endpoints: an ingest key adds events to its own service.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use forge_core::logs::LogLevel;
use forge_core::spool::BodyFormat;
use serde::Serialize;
use serde_json::json;

use super::logs_error;
use crate::api::areas::{TelemetryArea, TelemetryState};
use crate::error::{ApiError, ApiResult};

/// Seq's answer to a stored batch.
#[derive(Debug, Serialize)]
pub struct IngestResponse {
    #[serde(rename = "MinimumLevelAccepted")]
    pub minimum_level_accepted: Option<LogLevel>,
}

/// `POST /api/events/raw`: the Seq ingestion endpoint. Not under `/api/v1`
/// and without a session: the ingest key is the only credential, and it can
/// only add events to its own service.
pub async fn ingest(
    State(state): State<TelemetryState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<(StatusCode, Json<IngestResponse>)> {
    // The key first: nothing is decompressed or decoded for a stranger.
    let key = state.logs.key_for(key_of(&headers)).await.map_err(logs_error)?;
    let text = body_text(&headers, BodyFormat::Raw, body).await?;
    state.logs.ingest_for(&key, BodyFormat::Raw, text.as_bytes()).await.map_err(logs_error)?;

    Ok((StatusCode::CREATED, Json(IngestResponse { minimum_level_accepted: None })))
}

/// An ingest body as text: gunzipped, and OTLP protobuf as OTLP/JSON, on
/// a blocking thread (both are CPU work on untrusted input).
async fn body_text(headers: &HeaderMap, fmt: BodyFormat, body: axum::body::Bytes) -> ApiResult<String> {
    let header = |n: axum::http::header::HeaderName| headers.get(n).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let (content_type, encoding) =
        (header(axum::http::header::CONTENT_TYPE), header(axum::http::header::CONTENT_ENCODING));

    let decoded = tokio::task::spawn_blocking(move || {
        forge_proto::otlp::ingest_text(
            fmt == BodyFormat::OtlpJson,
            content_type.as_deref(),
            encoding.as_deref(),
            &body,
            MAX_INGEST_BYTES,
        )
    })
    .await
    .map_err(|e| ApiError::from(forge_core::DomainError::internal(e)))?;

    decoded.map_err(|e| match e {
        forge_proto::otlp::BodyError::TooLarge(_) | forge_proto::otlp::BodyError::TooComplex(_) => {
            ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, crate::error_codes::TOO_LARGE, e.to_string())
        }
        forge_proto::otlp::BodyError::Encoding(_) | forge_proto::otlp::BodyError::ProtobufElsewhere => {
            ApiError::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, crate::error_codes::UNSUPPORTED_MEDIA_TYPE, e.to_string())
        }
        other => ApiError::bad_request(other.to_string()),
    })
}

/// The request's ingest key (`X-Seq-ApiKey`, `X-Forge-Log-Key` or a Bearer token).
fn key_of(headers: &HeaderMap) -> &str {
    forge_core::log_formats::ingest_key(|n| headers.get(n).and_then(|v| v.to_str().ok())).unwrap_or_default()
}

/// Largest ingest body once decompressed (the request body limit is the
/// router's).
const MAX_INGEST_BYTES: usize = 16 * 1024 * 1024;

/// The other ingest formats, not under `/api/v1` because the ingest key is
/// the only credential (`Authorization: Bearer`, `X-Forge-Log-Key` or
/// `X-Seq-ApiKey`): `POST /v1/logs` (OTLP/HTTP JSON), `/api/ingest/ndjson`,
/// `/loki/api/v1/push` (JSON) and `/_bulk` or `/{index}/_bulk`
/// (Elasticsearch). Each answers the way its clients expect. OTLP may be
/// protobuf; gzip is read on every path.
async fn ingest_as(
    state: &TelemetryArea,
    fmt: BodyFormat,
    headers: &HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    use axum::response::IntoResponse;

    // Gzip and OTLP protobuf become text, so the worker reads JSON.
    // The key first: nothing is decompressed or decoded for a stranger.
    let key = state.logs.key_for(key_of(headers)).await.map_err(logs_error)?;
    let text = body_text(headers, fmt, body).await?;
    let count = state.logs.ingest_for(&key, fmt, text.as_bytes()).await.map_err(logs_error)?;

    Ok(match fmt {
        BodyFormat::OtlpJson => Json(json!({})).into_response(),
        BodyFormat::LokiJson => StatusCode::NO_CONTENT.into_response(),
        BodyFormat::EsBulk => {
            let reply = forge_core::log_formats::es_bulk_reply(&text);

            ([(axum::http::header::CONTENT_TYPE, "application/json")], reply).into_response()
        }
        // Syslog and GELF never arrive over HTTP (`format_of`).
        BodyFormat::Raw | BodyFormat::Ndjson | BodyFormat::Syslog | BodyFormat::Gelf => {
            (StatusCode::CREATED, Json(json!({ "accepted": count }))).into_response()
        }
    })
}

/// `POST /v1/logs`: OpenTelemetry logs (OTLP/HTTP, protobuf or JSON).
pub async fn ingest_otlp(
    State(state): State<TelemetryState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    ingest_as(&state, BodyFormat::OtlpJson, &headers, body).await
}

/// `POST /api/ingest/ndjson`: JSON lines.
pub async fn ingest_ndjson(
    State(state): State<TelemetryState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    ingest_as(&state, BodyFormat::Ndjson, &headers, body).await
}

/// `POST /loki/api/v1/push`: a Loki push request (JSON form).
pub async fn ingest_loki(
    State(state): State<TelemetryState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    ingest_as(&state, BodyFormat::LokiJson, &headers, body).await
}

/// `POST /_bulk`: an Elasticsearch bulk body.
pub async fn ingest_bulk(
    State(state): State<TelemetryState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    ingest_as(&state, BodyFormat::EsBulk, &headers, body).await
}

/// `POST /{index}/_bulk`: an Elasticsearch bulk body for one index (the
/// documents' own `_index` wins).
pub async fn ingest_index_bulk(
    State(state): State<TelemetryState>,
    Path(index): Path<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> ApiResult<axum::response::Response> {
    if forge_core::log_formats::format_of(&format!("/{index}/_bulk")).is_none() {
        return Err(ApiError::not_found("not an index name"));
    }

    ingest_as(&state, BodyFormat::EsBulk, &headers, body).await
}

