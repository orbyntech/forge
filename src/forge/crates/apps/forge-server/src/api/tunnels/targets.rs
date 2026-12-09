//! Resolving what a tunnel connects to: the [`TunnelTargets`] service's
//! errors as responses, and the choice a client must make.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::error::ApiError;
use crate::service_ports::ServicePort;
use forge_remote::tunnel_targets::TargetError;
pub use forge_remote::tunnel_targets::TargetSpec;

impl From<TargetError> for ApiError {
    fn from(e: TargetError) -> Self {
        match e {
            TargetError::NotFound(m) => Self::not_found(m),
            TargetError::BadRequest(m) => Self::bad_request(m),
            TargetError::Conflict(m) => Self::conflict(m),
            TargetError::Store(e) => e.into(),
            TargetError::Internal(e) => Self::internal(e),
        }
    }
}

/// A `409 ambiguous_target` with the entries the client may choose from.
pub(crate) fn ambiguous(choices: &[ServicePort]) -> Response {
    let body = json!({
        "type": "https://docs.orbyn.dev/errors/ambiguous_target",
        "title": "ambiguous_target",
        "status": 409,
        "detail": "the target runs on several nodes or ports; choose one with server_id and ports",
        "choices": choices,
    });
    let mut resp = (StatusCode::CONFLICT, Json(body)).into_response();
    resp.headers_mut()
        .insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/problem+json"));

    resp
}
