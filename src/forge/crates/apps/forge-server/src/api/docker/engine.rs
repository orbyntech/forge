//! Forwards Engine API calls to a node's Docker daemon.

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use forge_core::{Action, EntityRef, ServerId};
use forge_docker::catalog::{self, Class, Transfer};
use forge_docker::guard;
use http_body_util::BodyExt;
use serde_json::{Value, json};

use super::watched::{Starts, Watched};
use super::{action_for, class_name};
use crate::api::areas::RemoteState;
use crate::api::terminal::{CONNECT_FAILED, TapedStream};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Largest JSON body read for inspection (container create and friends).
pub const MAX_INSPECTED: usize = 1024 * 1024;
/// Largest streamed request body (image loads, builds, archive uploads).
pub const MAX_UPLOAD: usize = 8 * 1024 * 1024 * 1024;
/// Largest container inspect answer redacted in memory.
const MAX_INSPECT_ANSWER: usize = 8 * 1024 * 1024;
/// Longest query string forwarded.
const MAX_QUERY: usize = 8 * 1024;

/// Audit action of an Engine API call (`docker.api.<op>` is in `details.op`).
pub const AUDIT_API: &str = "docker.api";
/// The calls that start or join a program in a container.
const STARTS_COMMAND: [&str; 3] = ["exec.start", "container.attach", "container.attach_ws"];

/// Request headers passed to the daemon.
const REQUEST_HEADERS: &[&str] = &[
    "content-type",
    "x-registry-auth",
    "x-registry-config",
    "accept",
    // WebSocket attach (`/containers/{id}/attach/ws`).
    "sec-websocket-key",
    "sec-websocket-version",
    "sec-websocket-protocol",
    "sec-websocket-extensions",
];
/// Response headers passed back.
const RESPONSE_HEADERS: &[&str] = &[
    "content-type",
    "api-version",
    "docker-experimental",
    "ostype",
    "server",
    "docker-content-digest",
    "x-docker-container-path-stat",
    "sec-websocket-accept",
    "sec-websocket-protocol",
    "sec-websocket-extensions",
];

fn docker_error(status: StatusCode, code: &'static str, message: impl Into<String>) -> ApiError {
    ApiError::new(status, code, message)
}

/// Copies allow-listed headers.
fn copy_headers(from: &HeaderMap, to: &mut HeaderMap, allowed: &[&str]) {
    for name in allowed {
        for v in from.get_all(*name) {
            if let Ok(n) = HeaderName::from_bytes(name.as_bytes()) {
                to.append(n, v.clone());
            }
        }
    }
}

/// Query keys only, for the audit entry (values may name registries or
/// carry filters; never needed to understand the change).
fn query_keys(q: &str) -> Vec<String> {
    q.split('&').filter_map(|kv| kv.split('=').next()).filter(|k| !k.is_empty()).map(str::to_owned).collect()
}

pub async fn engine(
    State(state): State<RemoteState>,
    caller: Caller,
    Path((id, path)): Path<(ServerId, String)>,
    mut req: Request,
) -> Response {
    match forward(&state, &caller, id, &format!("/{path}"), &mut req).await {
        Ok(r) => r,
        Err(e) => e.into_response(),
    }
}

async fn forward(
    state: &RemoteState,
    caller: &Caller,
    id: ServerId,
    path: &str,
    req: &mut Request,
) -> ApiResult<Response> {
    let method = req.method().as_str().to_owned();
    let matched = catalog::lookup(&method, path).map_err(|e| match e {
        catalog::MatchError::Unknown { .. } => {
            docker_error(StatusCode::NOT_FOUND, "docker_unknown_endpoint", e.to_string())
        }
        catalog::MatchError::BadPath(_) => ApiError::bad_request(e.to_string()),
    })?;
    let query = req.uri().query().unwrap_or_default().to_owned();
    if query.len() > MAX_QUERY {
        return Err(ApiError::bad_request("query string too long"));
    }

    let endpoint = matched.endpoint;
    let resource = EntityRef::server(id);

    // 1. Read an inspected body and look for host access.
    let mut inspected: Option<Bytes> = None;
    let mut reasons: Vec<&'static str> = Vec::new();

    if endpoint.transfer == Transfer::Inspect {
        let body = std::mem::take(req.body_mut());
        let bytes = http_body_util::Limited::new(body, MAX_INSPECTED)
            .collect()
            .await
            .map_err(|_| docker_error(StatusCode::PAYLOAD_TOO_LARGE, "body_too_large", "request body over 1 MiB"))?
            .to_bytes();

        if !bytes.is_empty() {
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|e| ApiError::bad_request(format!("the request body is not JSON: {e}")))?;
            reasons = guard::host_access(endpoint.op, &v);
        }

        inspected = Some(bytes);
    }

    let class = guard::effective_class(endpoint.class, &reasons);

    // 2. Authorize (denials are audited by `authorize_with`).
    let denied = json!({ "op": endpoint.op, "method": method, "path": matched.path, "host_access": reasons });
    caller.authorize_with(action_for(class), resource.clone(), denied).await?;

    // 3. The node's endpoint.
    let (_, target) = state.docker.target(id, false).await.map_err(|e| match e {
        forge_core::DomainError::Conflict(m) => docker_error(StatusCode::CONFLICT, "docker_endpoint_unavailable", m),
        other => other.into(),
    })?;
    let server = state.docker.server(id).await.map_err(|_| ApiError::not_found("server not found"))?;

    // 4. Build the upstream request.
    let version = matched.version.as_deref().map(|v| format!("/{v}")).unwrap_or_default();

    let uri = if query.is_empty() {
        format!("http://docker{version}{}", matched.path)
    } else {
        format!("http://docker{version}{}?{query}", matched.path)
    };

    let mut builder = axum::http::Request::builder().method(method.as_str()).uri(uri).header(header::HOST, "docker");
    if let Some(h) = builder.headers_mut() {
        copy_headers(req.headers(), h, REQUEST_HEADERS);
    }

    let hijack = endpoint.transfer == Transfer::Hijack;
    let client_upgrade = if hijack {
        let upgrade = req.headers().get(header::UPGRADE).cloned();

        let Some(upgrade) = upgrade else {
            return Err(ApiError::bad_request(
                "this endpoint upgrades the connection: send `Connection: Upgrade` and `Upgrade: tcp` (or a WebSocket)",
            ));
        };

        builder = builder.header(header::CONNECTION, "Upgrade").header(header::UPGRADE, upgrade);
        Some(req.extensions_mut().remove::<hyper::upgrade::OnUpgrade>().ok_or_else(|| {
            ApiError::bad_request("this connection cannot be upgraded (HTTP/2 or a proxy that drops Upgrade)")
        })?)
    } else {
        None
    };

    let body = match inspected {
        Some(b) => Body::from(b),
        None => Body::new(http_body_util::Limited::new(std::mem::take(req.body_mut()), MAX_UPLOAD)),
    };

    let upstream = builder.body(body).map_err(|e| ApiError::bad_request(e.to_string()))?;

    // 5. Send it.
    let audit = class != Class::Read;
    let details = |status: u16| {
        json!({
            "op": endpoint.op, "method": method, "path": matched.path, "query": query_keys(&query),
            "status": status, "class": class_name(class), "host_access": reasons,
        })
    };

    let mut watched = None;

    // A command inside a container never runs without its entry (D-332).
    if STARTS_COMMAND.contains(&endpoint.op) {
        let what = Starts::of(target.clone(), &matched.path).await;
        what.check(state, caller, &server).await?;
        let mut starting = details(0);
        starting["status"] = serde_json::Value::from("starting");
        caller.audit_first(AUDIT_API, &resource, Some(server.workspace_id), starting).await?;
        watched = Some(Watched::start(state, caller, &server, what).await?);
    }

    let resp = match target.send(upstream).await {
        Ok(r) => r,
        Err(e) => {
            if let Some(w) = watched {
                w.without_stream(CONNECT_FAILED);
            }

            if audit {
                caller.audit_failed(AUDIT_API, &resource, Some(server.workspace_id), details(0), &e.to_string()).await;
            }

            return Err(docker_error(StatusCode::BAD_GATEWAY, "docker_unreachable", e.to_string()));
        }
    };

    let status = resp.status();

    if audit {
        caller.audit(AUDIT_API, &resource, Some(server.workspace_id), details(status.as_u16())).await;
    }

    let (parts, body) = resp.into_parts();

    // 6. Upgraded streams: join the two connections.
    if let Some(client_upgrade) = client_upgrade {
        if status != StatusCode::SWITCHING_PROTOCOLS {
            // The daemon refused (no such container, …) or runs it detached:
            // pass its answer on.
            if let Some(w) = watched {
                w.without_stream(if status.is_success() { "detached" } else { "refused" });
            }

            return Ok(passthrough(&parts, Body::new(body)));
        }

        let mut out = passthrough(&parts, Body::empty());

        for n in [header::CONNECTION, header::UPGRADE] {
            if let Some(v) = parts.headers.get(&n) {
                out.headers_mut().insert(n, v.clone());
            }
        }

        let upstream_upgrade = hyper::upgrade::on(axum::http::Response::from_parts(parts, body));
        tokio::spawn(async move {
            let (Ok(up), Ok(down)) = (upstream_upgrade.await, client_upgrade.await) else {
                tracing::debug!("docker upgrade did not complete");
                return;
            };

            let mut watched = watched;
            let up = hyper_util::rt::TokioIo::new(up);
            let mut up = match &mut watched {
                Some(w) => w.tap(up),
                None => TapedStream { inner: up, taped: None },
            };

            let mut down = hyper_util::rt::TokioIo::new(down);
            let (sent, received) = match tokio::io::copy_bidirectional(&mut down, &mut up).await {
                Ok(bytes) => bytes,
                Err(e) => {
                    tracing::debug!(error = %e, "docker stream ended");
                    (0, 0)
                }
            };

            if let Some(w) = watched {
                w.ended(sent, received).await;
            }
        });

        return Ok(out);
    }

    // 7. A container inspect without `container.inspect_env`: redact values.
    if endpoint.op == "container.inspect"
        && status.is_success()
        && !caller.can(Action::ContainerInspectEnv, resource.clone()).await
    {
        let bytes = http_body_util::Limited::new(body, MAX_INSPECT_ANSWER)
            .collect()
            .await
            .map_err(|e| docker_error(StatusCode::BAD_GATEWAY, "docker_unreachable", e.to_string()))?
            .to_bytes();
        let mut v: Value = serde_json::from_slice(&bytes)
            .map_err(|e| docker_error(StatusCode::BAD_GATEWAY, "docker_bad_answer", e.to_string()))?;
        catalog::redact_env(&mut v);
        let mut out =
            passthrough(&parts, Body::from(serde_json::to_vec(&v).map_err(forge_core::DomainError::internal)?));
        out.headers_mut().insert("x-forge-redacted", HeaderValue::from_static("Config.Env"));

        return Ok(out);
    }

    Ok(passthrough(&parts, Body::new(body)))
}

/// The daemon's status and allow-listed headers, with `body`.
fn passthrough(parts: &axum::http::response::Parts, body: Body) -> Response {
    let mut out = Response::new(body);
    *out.status_mut() = parts.status;
    copy_headers(&parts.headers, out.headers_mut(), RESPONSE_HEADERS);

    out
}

#[cfg(test)]
mod tests {
    use super::query_keys;

    #[test]
    fn only_the_names_of_query_values_are_kept() {
        assert_eq!(query_keys("all=1&filters=%7B%7D&"), vec!["all", "filters"]);
    }
}
