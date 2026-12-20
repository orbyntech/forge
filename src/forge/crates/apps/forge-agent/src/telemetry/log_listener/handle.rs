//! The paths, the API-key headers and the handling of one request.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use bytes::Bytes;
use forge_core::spool::BodyFormat;
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;

use super::{Gate, Refusal, now_ms};
use crate::telemetry::spool::{Spool, SpoolError};

/// The listener's port (Seq's), reserved on every node.
pub const PORT: u16 = forge_core::reserved_ports::LOG_LISTENER_PORT;
/// The path Seq clients post to.
pub const PATH: &str = forge_core::log_formats::SEQ_PATH;
/// The header carrying the ingest key.
pub const KEY_HEADER: &str = "x-seq-apikey";
/// The OTLP/HTTP logs path (JSON encoding).
pub const OTLP_PATH: &str = forge_core::log_formats::OTLP_PATH;
/// The JSON-lines path.
pub const NDJSON_PATH: &str = forge_core::log_formats::NDJSON_PATH;

/// The body format a path takes, or `None` for an unknown path.
#[must_use]
pub fn format_of(path: &str) -> Option<forge_core::spool::BodyFormat> {
    forge_core::log_formats::format_of(path)
}

/// The ingest key of a request (see [`forge_core::log_formats::ingest_key`]).
#[must_use]
pub fn request_key(headers: &http::HeaderMap) -> Option<&str> {
    forge_core::log_formats::ingest_key(|n| headers.get(n).and_then(|v| v.to_str().ok()))
}

/// [`reply`] with a body built per request.
fn reply_owned(status: StatusCode, body: std::borrow::Cow<'static, str>) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(match body {
        std::borrow::Cow::Borrowed(b) => Bytes::from_static(b.as_bytes()),
        std::borrow::Cow::Owned(b) => Bytes::from(b),
    }));
    *r.status_mut() = status;
    r.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));

    r
}

fn reply(status: StatusCode, body: &'static str) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::from_static(body.as_bytes())));
    *r.status_mut() = status;
    r.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));

    r
}

/// Answers one request.
pub async fn handle(spool: &Arc<Spool>, gate: &Gate, local: IpAddr, req: Request<Incoming>) -> Response<Full<Bytes>> {
    let Some(fmt) = format_of(req.uri().path()) else {
        return reply(StatusCode::NOT_FOUND, r#"{"Error":"not found"}"#);
    };

    if req.method() != Method::POST {
        return reply(StatusCode::METHOD_NOT_ALLOWED, r#"{"Error":"POST only"}"#);
    }

    let key = request_key(req.headers());
    let hash = match gate.admit(key, local, Instant::now()) {
        Ok(h) => h,
        Err(Refusal::Unauthorized) => {
            return reply(StatusCode::UNAUTHORIZED, r#"{"Error":"missing or unknown API key"}"#);
        }
        Err(Refusal::RateLimited) => {
            spool.count_refused();
            return reply(StatusCode::TOO_MANY_REQUESTS, r#"{"Error":"rate limited"}"#);
        }
    };

    if spool.accepting().is_err() {
        spool.count_refused();
        return reply(StatusCode::TOO_MANY_REQUESTS, r#"{"Error":"the node's log spool is full"}"#);
    }

    let cap = usize::try_from(gate.limits().max_body_bytes).unwrap_or(usize::MAX);

    if req
        .headers()
        .get(http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse::<usize>().ok())
        .is_some_and(|n| n > cap)
    {
        return reply(StatusCode::PAYLOAD_TOO_LARGE, r#"{"Error":"body too large"}"#);
    }

    let header = |n: http::header::HeaderName| req.headers().get(n).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let (content_type, encoding) = (header(http::header::CONTENT_TYPE), header(http::header::CONTENT_ENCODING));

    let body = match Limited::new(req.into_body(), cap).collect().await {
        Ok(b) => b.to_bytes(),
        Err(_) => return reply(StatusCode::PAYLOAD_TOO_LARGE, r#"{"Error":"body too large"}"#),
    };

    // Gzip and OTLP protobuf become text here, so the spool holds JSON.
    let otlp = fmt == BodyFormat::OtlpJson;

    // Decoding is CPU work on untrusted input: off the async runtime.
    let decoded = tokio::task::spawn_blocking(move || {
        forge_proto::otlp::ingest_text(otlp, content_type.as_deref(), encoding.as_deref(), &body, cap)
    })
    .await;

    let Ok(decoded) = decoded else {
        return reply(StatusCode::SERVICE_UNAVAILABLE, r#"{"Error":"the node could not read the body"}"#);
    };

    let text = match decoded {
        Ok(t) => t,
        Err(forge_proto::otlp::BodyError::TooLarge(_) | forge_proto::otlp::BodyError::TooComplex(_)) => {
            return reply(StatusCode::PAYLOAD_TOO_LARGE, r#"{"Error":"body too large"}"#);
        }
        Err(e @ (forge_proto::otlp::BodyError::Encoding(_) | forge_proto::otlp::BodyError::ProtobufElsewhere)) => {
            tracing::debug!(error = %e, "ingest body refused");
            return reply(StatusCode::UNSUPPORTED_MEDIA_TYPE, r#"{"Error":"unsupported encoding or content type"}"#);
        }
        Err(_) => return reply(StatusCode::BAD_REQUEST, r#"{"Error":"the body could not be read"}"#),
    };

    // Each client expects its own answer: OTLP an empty response, Loki
    // 204, Elasticsearch an item per action, Seq `MinimumLevelAccepted`.
    let ok: (StatusCode, std::borrow::Cow<'static, str>) = match fmt {
        BodyFormat::OtlpJson => (StatusCode::OK, "{}".into()),
        BodyFormat::LokiJson => (StatusCode::NO_CONTENT, "".into()),
        BodyFormat::EsBulk => (StatusCode::OK, forge_core::log_formats::es_bulk_reply(&text).into()),
        // Syslog and GELF never arrive over HTTP (`format_of`).
        BodyFormat::Raw | BodyFormat::Ndjson | BodyFormat::Syslog | BodyFormat::Gelf => {
            (StatusCode::CREATED, r#"{"MinimumLevelAccepted":null}"#.into())
        }
    };

    if text.trim().is_empty() {
        return reply_owned(ok.0, ok.1);
    }

    let (spool2, key_hex) = (spool.clone(), hex::encode(hash));
    let r = tokio::task::spawn_blocking(move || spool2.append_app_log_as(&key_hex, fmt, &text, now_ms())).await;
    match r {
        Ok(Ok(())) => reply_owned(ok.0, ok.1),
        Ok(Err(SpoolError::Full | SpoolError::DiskLow)) => {
            spool.count_refused();
            reply(StatusCode::TOO_MANY_REQUESTS, r#"{"Error":"the node's log spool is full"}"#)
        }
        Ok(Err(SpoolError::Io(e))) => {
            tracing::warn!(error = %e, "appending to the spool failed");
            reply(StatusCode::SERVICE_UNAVAILABLE, r#"{"Error":"the node could not store the events"}"#)
        }
        Err(_) => reply(StatusCode::SERVICE_UNAVAILABLE, r#"{"Error":"the node could not store the events"}"#),
    }
}
