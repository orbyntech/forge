//! The HTTP transport: authentication, origin checks and JSON-RPC framing.

use axum::Extension;
use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_core::model::{AgentConnection, SessionKind};
use serde_json::{Value, json};

use super::connectors::{resource_url, www_authenticate};
use crate::api::areas::ConnectorsState;
use crate::auth::bearer;

use super::protocol::{Era, Fail, Message};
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

/// `POST /mcp`: one JSON-RPC message. Every answer, errors and challenges
/// included, is `no-store`.
pub async fn post(
    State(state): State<ConnectorsState>,
    Extension(router): Extension<McpRouter>,
    origin: crate::request_origin::RequestOrigin,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut r = handle(&state, &router, &origin, &headers, &body).await;
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    r
}

/// What a request runs with once it is authenticated.
pub(crate) struct Ctx<'a> {
    pub(crate) state: &'a ConnectorsState,
    pub(crate) router: &'a McpRouter,
    pub(crate) token: &'a str,
    pub(crate) connection: &'a AgentConnection,
    /// The console address approval links name.
    pub(crate) console: String,
}

async fn handle(
    state: &ConnectorsState,
    router: &McpRouter,
    origin: &crate::request_origin::RequestOrigin,
    headers: &HeaderMap,
    body: &Bytes,
) -> Response {
    if !state.config.mcp.enabled {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "MCP is not enabled on this Forge" }))).into_response();
    }

    if !origin_ok(state, origin, headers) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "origin not allowed" }))).into_response();
    }

    let resource = match resource_url(state) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };

    // Only a connector's token for this resource; never API keys, CLI or
    // browser sessions (RFC 8707 audience separation).
    let Some(token) = bearer(headers).filter(|t| !t.starts_with("fk_")) else {
        return unauthorized(state, None);
    };

    let session = match state.identity.authenticate(token, SessionKind::Bearer).await {
        Ok(Some(s)) => s,
        Ok(None) => return unauthorized(state, Some("invalid_token")),
        Err(e) => {
            tracing::warn!(error = %e, "MCP authentication failed");
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "try again" }))).into_response();
        }
    };

    let Some(mut connection) = session.connection.clone().filter(|c| c.resource == resource) else {
        return unauthorized(state, Some("invalid_token"));
    };

    // The server-wide cap applies to connections approved before it was lowered.
    connection.mode = connection.mode.min(state.config.mcp.max_mode);
    state.identity.touch_connection(&connection).await;

    if body.len() > MAX_REQUEST_BYTES {
        return Fail::new(StatusCode::PAYLOAD_TOO_LARGE, protocol::INVALID_REQUEST, "request too large")
            .into_response();
    }

    if let Err(status) = protocol::check_media(headers) {
        return Fail::new(status, protocol::INVALID_REQUEST, "send and accept application/json").into_response();
    }

    // Envelope, then era, then (modern) metadata and mirrored headers: no
    // message reaches a method before all of it holds.
    let msg = match protocol::parse(body) {
        Ok(m) => m,
        Err(f) => return f.into_response(),
    };

    let era = match protocol::select(headers, &msg) {
        Ok(e) => e,
        Err(f) => return f.into_response(),
    };

    if era == Era::Modern
        && let Err(f) = protocol::check_modern(headers, &msg)
    {
        return f.into_response();
    }

    // Notifications and (legacy) client replies: acknowledged; nothing runs.
    let Message::Request { id, method, params } = msg else {
        return StatusCode::ACCEPTED.into_response();
    };

    let params = Value::Object(params);
    let ctx = Ctx { state, router, token, connection: &connection, console: origin.origin() };

    match era {
        Era::Legacy => legacy(&ctx, id, &method, &params).await,
        Era::Modern => modern(&ctx, id, &method, &params).await,
    }
}

/// Methods of the `initialize` era. Unknown methods answer 200 with a
/// JSON-RPC error, as before.
async fn legacy(ctx: &Ctx<'_>, id: Value, method: &str, params: &Value) -> Response {
    let c = ctx.connection;

    let reply = match method {
        "initialize" => rpc_result(id, initialize(params, c)),
        "ping" => rpc_result(id, empty()),
        "tools/list" => rpc_result(id, listed("tools", list(c, Offer::of(&ctx.state.config.mcp)))),
        "tools/call" => match call(ctx, params, Era::Legacy).await {
            Ok(r) => rpc_result(id, r),
            Err((code, m)) => rpc_error(id, code, &m),
        },
        "resources/list" => rpc_result(id, listed("resources", Vec::new())),
        "resources/templates/list" => rpc_result(id, listed("resourceTemplates", Vec::new())),
        "prompts/list" => rpc_result(id, listed("prompts", Vec::new())),
        _ => rpc_error(id, protocol::METHOD_NOT_FOUND, "method not found"),
    };

    Json(reply).into_response()
}

/// Methods of the 2026-07-28 era: no handshake, every result complete.
/// Resources and prompts are not advertised, so they are unknown methods.
async fn modern(ctx: &Ctx<'_>, id: Value, method: &str, params: &Value) -> Response {
    let c = ctx.connection;

    let result = match method {
        "server/discover" => cacheable(discover(c)),
        "ping" => empty(),
        "tools/list" => cacheable(listed("tools", list(c, Offer::of(&ctx.state.config.mcp)))),
        "tools/call" => match call(ctx, params, Era::Modern).await {
            Ok(r) => r,
            Err((code, m)) => {
                let status = match code {
                    protocol::INVALID_PARAMS => StatusCode::BAD_REQUEST,
                    _ => StatusCode::INTERNAL_SERVER_ERROR,
                };

                return Fail::new(status, code, m).with_id(&id).into_response();
            }
        },
        "initialize" => {
            return Fail::new(
                StatusCode::BAD_REQUEST,
                protocol::INVALID_REQUEST,
                "initialize is not part of this protocol version: send requests directly",
            )
            .with_id(&id)
            .with_data(json!({ "supported": protocol::MODERN_VERSIONS }))
            .into_response();
        }
        _ => {
            return Fail::new(StatusCode::NOT_FOUND, protocol::METHOD_NOT_FOUND, "method not found")
                .with_id(&id)
                .into_response();
        }
    };

    Json(rpc_result(id, complete(result))).into_response()
}
