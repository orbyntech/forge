//! The HTTP transport: authentication, origin checks and JSON-RPC framing.

use axum::Extension;
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_core::model::SessionKind;
use serde_json::{Value, json};

use super::connectors::{resource_url, www_authenticate};
use crate::api::areas::ConnectorsState;
use crate::auth::bearer;

use super::*;

// ------------------------------------------------------------ transport

pub(crate) fn unauthorized(state: &ConnectorsState, error: Option<&str>) -> Response {
    let header = match www_authenticate(state, error) {
        Ok(h) => h,
        Err(e) => return e.into_response(),
    };

    let mut r = (StatusCode::UNAUTHORIZED, Json(json!({ "error": error.unwrap_or("invalid_token") }))).into_response();

    if let Ok(v) = HeaderValue::from_str(&header) {
        r.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }

    r
}

pub(crate) fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub(crate) fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// Browsers send `Origin`; it must be the request's own origin on an
/// allowed host, or the pinned address (same-origin, not DNS-rebinding
/// protection: with allowed hosts `*` a rebound name is its own origin, so
/// only the bearer token stops it; narrow `allowed_hosts` to block
/// rebinding). Server-to-server connectors send none.
pub(crate) fn origin_ok(
    state: &ConnectorsState,
    origin: &crate::request_origin::RequestOrigin,
    headers: &HeaderMap,
) -> bool {
    crate::request_origin::origin_header_ok(state, origin, headers)
}

/// `GET` and `DELETE /mcp`: this server keeps no stream or session.
pub async fn not_allowed() -> Response {
    let mut r = StatusCode::METHOD_NOT_ALLOWED.into_response();
    r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("POST"));

    r
}

/// `POST /mcp`: one JSON-RPC message.
pub async fn post(
    State(state): State<ConnectorsState>,
    Extension(router): Extension<McpRouter>,
    origin: crate::request_origin::RequestOrigin,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.config.mcp.enabled {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "MCP is not enabled on this Forge" }))).into_response();
    }

    if !origin_ok(&state, &origin, &headers) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "origin not allowed" }))).into_response();
    }

    let resource = match resource_url(&state) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };

    // Only a connector's token for this resource; never API keys, CLI or
    // browser sessions (RFC 8707 audience separation).
    let Some(token) = bearer(&headers).filter(|t| !t.starts_with("fk_")) else {
        return unauthorized(&state, None);
    };

    let session = match state.identity.authenticate(token, SessionKind::Bearer).await {
        Ok(Some(s)) => s,
        Ok(None) => return unauthorized(&state, Some("invalid_token")),
        Err(e) => {
            tracing::warn!(error = %e, "MCP authentication failed");
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "try again" }))).into_response();
        }
    };

    let Some(mut connection) = session.connection.clone().filter(|c| c.resource == resource) else {
        return unauthorized(&state, Some("invalid_token"));
    };

    // The server-wide cap applies to connections approved before it was lowered.
    connection.mode = connection.mode.min(state.config.mcp.max_mode);
    state.identity.touch_connection(&connection).await;

    if let Some(v) = headers.get("mcp-protocol-version").and_then(|v| v.to_str().ok())
        && !PROTOCOL_VERSIONS.contains(&v)
    {
        return (StatusCode::BAD_REQUEST, Json(rpc_error(Value::Null, -32600, "unsupported MCP-Protocol-Version")))
            .into_response();
    }

    if body.len() > MAX_REQUEST_BYTES {
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(rpc_error(Value::Null, -32600, "request too large")))
            .into_response();
    }

    let msg: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, Json(rpc_error(Value::Null, -32700, "parse error"))).into_response();
        }
    };

    let Some(obj) = msg.as_object() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(rpc_error(Value::Null, -32600, "send one JSON-RPC message (no batches)")),
        )
            .into_response();
    };

    let method = obj.get("method").and_then(Value::as_str).unwrap_or_default();

    let Some(id) = obj.get("id").cloned() else {
        // Notifications and responses: acknowledged, nothing to return.
        return StatusCode::ACCEPTED.into_response();
    };

    let params = obj.get("params").cloned().unwrap_or(Value::Null);

    let reply = match method {
        "initialize" => rpc_result(id, initialize(&params, &connection)),
        "ping" => rpc_result(id, json!({})),
        "tools/list" => rpc_result(id, json!({ "tools": list(&connection) })),
        "tools/call" => match call(&state, &router, token, &connection, &params, &origin.origin()).await {
            Ok(r) => rpc_result(id, r),
            Err((code, m)) => rpc_error(id, code, &m),
        },
        "resources/list" => rpc_result(id, json!({ "resources": [] })),
        "resources/templates/list" => rpc_result(id, json!({ "resourceTemplates": [] })),
        "prompts/list" => rpc_result(id, json!({ "prompts": [] })),
        _ => rpc_error(id, -32601, "method not found"),
    };

    let mut r = Json(reply).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    r
}
