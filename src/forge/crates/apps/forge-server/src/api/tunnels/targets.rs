//! Resolving what a tunnel connects to.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use forge_core::model::AgentStatus;
use forge_core::ports::ServerRepository;
use forge_core::tunnels::TunnelTargetKind;
use forge_core::*;
use serde::Deserialize;
use serde_json::json;

use crate::error::{ApiError, ApiResult};
use crate::service_ports::{LOOPBACK, ServicePort, role_for_target};
use crate::state::AppState;

/// What the client asks to reach.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetSpec {
    /// `app`, `stack`, `package`, `ssh` or `raw`.
    #[schemars(with = "String")]
    pub kind: TunnelTargetKind,
    /// The service: an app by name, id or `<environment>/<name>`; a stack
    /// service as `<stack>/<service>`; a package by package id or
    /// installation id; for `ssh` and `raw` the node (label or id).
    #[serde(rename = "ref", default)]
    pub target: String,
    /// The node, when the service runs on several (or for `ssh`/`raw`).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server_id: Option<ServerId>,
    /// Stack service name, when `ref` names the stack alone.
    #[serde(default)]
    pub service: Option<String>,
    /// Keep only these remote ports; one for a tunnel. Required for `raw`.
    #[serde(default, deserialize_with = "ports_field")]
    #[schemars(with = "Option<Vec<u16>>")]
    pub ports: Option<Vec<u16>>,
}

/// Ports as a JSON array, a comma-separated string or `"*"` (every port).
pub(crate) fn ports_field<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<u16>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        List(Vec<u16>),
        Text(String),
    }
    let Some(raw) = Option::<Raw>::deserialize(d)? else { return Ok(None) };
    let mut ports = match raw {
        Raw::List(l) => l,
        Raw::Text(s) if s.trim() == "*" || s.trim().is_empty() => Vec::new(),
        Raw::Text(s) => s
            .split(',')
            .map(|p| p.trim().parse::<u16>().map_err(|_| serde::de::Error::custom(format!("bad port {p:?}"))))
            .collect::<Result<Vec<u16>, _>>()?,
    };

    if ports.contains(&0) {
        return Err(serde::de::Error::custom("ports are 1 to 65535"));
    }

    ports.sort_unstable();
    ports.dedup();

    Ok(Some(ports))
}

/// The node `spec` names for `ssh` and `raw`: `server_id`, else `ref` as an
/// id, else `ref` as a node label.
pub(crate) async fn node_of(
    state: &AppState,
    ws: WorkspaceId,
    spec: &TargetSpec,
) -> ApiResult<forge_core::model::Server> {
    if let Some(id) = spec.server_id.or_else(|| spec.target.parse().ok()) {
        return state.store.get_server(id).await.map_err(|_| ApiError::not_found("server not found"));
    }

    let mut servers = state.store.list_servers(Some(ws)).await?;
    servers.retain(|s| s.status != AgentStatus::Revoked);
    let refs: Vec<&forge_core::model::Server> = servers.iter().collect();
    let labels = crate::names::node_labels(&refs, &crate::names::stored_labels(state, ws).await.map_err(internal)?);
    let found =
        servers.iter().find(|s| labels.get(&s.id).is_some_and(|l| l.label == spec.target) || s.hostname == spec.target);

    found.cloned().ok_or_else(|| ApiError::not_found(format!("no node named {:?}", spec.target)))
}

pub(crate) fn internal(e: String) -> ApiError {
    tracing::error!(error = %e, "tunnel target resolution failed");
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "internal error")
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

/// Resolves a target to catalogue entries: the ones of its kind that match
/// `ref` (and `service`, `server_id`, `ports`). A raw target becomes one
/// synthetic entry. `online_only` keeps nodes that are online (tunnels);
/// grants cover offline nodes too.
pub(crate) async fn resolve(
    state: &AppState,
    ws: WorkspaceId,
    spec: &TargetSpec,
    online_only: bool,
) -> ApiResult<Vec<ServicePort>> {
    if spec.kind == TunnelTargetKind::Raw {
        let server = node_of(state, ws, spec).await?;
        let labels = crate::names::stored_labels(state, ws).await.map_err(internal)?;
        let label = labels.get(&server.id).map_or_else(|| crate::names::derived_label(&server), |(l, _)| l.clone());
        let ports = spec.ports.clone().unwrap_or_default();
        if ports.is_empty() {
            return Err(ApiError::bad_request("a raw target needs `ports`"));
        }

        return Ok(ports
            .into_iter()
            .map(|port| ServicePort {
                kind: TunnelTargetKind::Raw,
                id: server.id.to_string(),
                name: label.clone(),
                stack: None,
                service: None,
                label: format!("port {port} on {label}"),
                environment_id: None,
                environment: None,
                server_id: server.id,
                server: label.clone(),
                online: server.status == AgentStatus::Online,
                port,
                proto: "tcp".into(),
                role: role_for_target(port).to_owned(),
                dial_ip: LOOPBACK.to_owned(),
            })
            .collect());
    }

    let q = match (&spec.kind, &spec.service) {
        (TunnelTargetKind::Stack, Some(svc)) if !spec.target.contains('/') => format!("{}/{svc}", spec.target),
        _ => spec.target.clone(),
    };

    if q.trim().is_empty() {
        return Err(ApiError::bad_request("`ref` names the service or node"));
    }

    let all = crate::service_ports::catalogue(state, ws).await.map_err(internal)?;
    let mut hits: Vec<ServicePort> = all
        .into_iter()
        .filter(|e| e.kind == spec.kind && e.matches(&q))
        .filter(|e| spec.server_id.is_none_or(|s| e.server_id == s))
        .filter(|e| spec.ports.as_ref().is_none_or(|p| p.is_empty() || p.contains(&e.port)))
        .collect();

    if hits.is_empty() {
        return Err(ApiError::not_found(format!("no {} named {q:?} with those ports or on that node", spec.kind)));
    }

    if online_only {
        hits.retain(|e| e.online);

        if hits.is_empty() {
            return Err(ApiError::conflict(format!("{q} runs on no node that is online")));
        }
    }

    Ok(hits)
}
