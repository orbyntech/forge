//! The Docker API endpoint of a node: its state, enabling and disabling it.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::model::{DockerEndpoint, NewJob};
use forge_core::{Action, EntityRef, ServerId};
use forge_nodes::jobs::docker_endpoint::{DISABLE_KIND, ENABLE_KIND};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

pub const AUDIT_ENABLE: &str = "docker.endpoint.enable";
pub const AUDIT_DISABLE: &str = "docker.endpoint.disable";

/// A node's Docker API endpoint as the console and CLI see it.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct EndpointView {
    /// `disabled`, `pending`, `enabled` or `failed`.
    pub state: String,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub engine_version: Option<String>,
    pub api_version: Option<String>,
    /// SHA-256 of the node's Docker CA certificate (hex).
    pub ca_fingerprint: Option<String>,
    /// When dockerd's certificate expires (epoch ms).
    pub daemon_cert_not_after: Option<i64>,
    pub last_error: Option<String>,
    pub updated_at: Option<i64>,
}

fn view(ep: Option<&DockerEndpoint>) -> EndpointView {
    match ep {
        None => EndpointView {
            state: "disabled".into(),
            host: None,
            port: None,
            engine_version: None,
            api_version: None,
            ca_fingerprint: None,
            daemon_cert_not_after: None,
            last_error: None,
            updated_at: None,
        },
        Some(e) => EndpointView {
            state: e.state.to_string(),
            host: Some(e.host.clone()),
            port: Some(e.port),
            engine_version: e.engine_version.clone(),
            api_version: e.api_version.clone(),
            ca_fingerprint: forge_pki::cert_fingerprint(&e.ca_cert_pem),
            daemon_cert_not_after: Some(e.daemon_cert_not_after.0),
            last_error: e.last_error.clone(),
            updated_at: Some(e.updated_at.0),
        },
    }
}

pub async fn status(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<EndpointView>> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;
    Ok(Json(view(state.docker.endpoint(id).await?.as_ref())))
}

pub async fn check(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<EndpointView>> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;
    let ep = state.docker.check(id).await?;

    Ok(Json(view(Some(&ep))))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnableRequest {
    /// Address the control plane dials (an IP address or DNS name of the
    /// node). Default: the address its agent connects from.
    #[serde(default)]
    pub host: Option<String>,
    /// TCP port dockerd listens on. Default 2376.
    #[serde(default)]
    pub port: Option<u16>,
    /// Address dockerd binds; default `host` when it is one of the node's
    /// addresses. `0.0.0.0` listens on all of them.
    #[serde(default)]
    pub listen: Option<std::net::IpAddr>,
    /// Enabling restarts dockerd. Without `live-restore`, running containers
    /// stop (those with a restart policy start again): set this to accept.
    #[serde(default)]
    pub acknowledge_restart: bool,
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct JobStarted {
    pub job_id: String,
}

/// A host the control plane can dial: an IP address or a DNS name.
fn valid_host(h: &str) -> bool {
    h.parse::<std::net::IpAddr>().is_ok()
        || (!h.is_empty()
            && h.len() <= 253
            && h.split('.').all(|l| {
                !l.is_empty()
                    && l.len() <= 63
                    && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && !l.starts_with('-')
                    && !l.ends_with('-')
            }))
}

pub async fn enable(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<EnableRequest>,
) -> ApiResult<(StatusCode, Json<JobStarted>)> {
    let resource = EntityRef::server(id);
    caller.authorize(Action::ServerCommand, resource.clone()).await?;
    let server = state.docker.server(id).await.map_err(|_| ApiError::not_found("server not found"))?;

    let host = match req.host {
        Some(h) => h,
        None => default_host(&state, id).await?,
    };

    if !valid_host(&host) {
        return Err(ApiError::bad_request("`host` must be an IP address or a DNS name"));
    }

    let port = req.port.unwrap_or(forge_catalog::docker_tls::DEFAULT_PORT);
    if port < 1024 {
        return Err(ApiError::bad_request("`port` must be 1024 or higher"));
    }

    let payload = json!({
        "server_id": id, "host": host, "port": port, "listen": req.listen,
        "acknowledge_restart": req.acknowledge_restart,
    });
    let job = state
        .jobs
        .submit(NewJob {
            kind: ENABLE_KIND.into(),
            workspace_id: Some(server.workspace_id),
            resource: resource.clone(),
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: None,
            payload: payload.clone(),
            max_attempts: 1,
        })
        .await?;
    caller
        .audit(AUDIT_ENABLE, &resource, Some(server.workspace_id), json!({ "job_id": job.id, "request": payload }))
        .await;

    Ok((StatusCode::ACCEPTED, Json(JobStarted { job_id: job.id.to_string() })))
}

/// Where the node is reached by default: the address its agent connects
/// from, else the one in its facts.
async fn default_host(state: &Remote, id: ServerId) -> ApiResult<String> {
    state.nodes.known_address(id).await?.ok_or_else(|| {
        ApiError::bad_request("no address known for this node: pass `host` (the address the control plane dials)")
    })
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DisableQuery {
    /// Forget the endpoint without asking the node (when the node is gone).
    #[serde(default)]
    pub force: bool,
}

pub async fn disable(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<DisableQuery>,
) -> ApiResult<(StatusCode, Json<JobStarted>)> {
    let resource = EntityRef::server(id);
    caller.authorize(Action::ServerCommand, resource.clone()).await?;
    let server = state.docker.server(id).await.map_err(|_| ApiError::not_found("server not found"))?;

    if state.docker.endpoint(id).await?.is_none() {
        return Err(ApiError::conflict("this node's Docker API endpoint is not enabled"));
    }

    let payload = json!({ "server_id": id, "force": q.force });
    let job = state
        .jobs
        .submit(NewJob {
            kind: DISABLE_KIND.into(),
            workspace_id: Some(server.workspace_id),
            resource: resource.clone(),
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: None,
            payload: payload.clone(),
            max_attempts: 1,
        })
        .await?;
    caller
        .audit(AUDIT_DISABLE, &resource, Some(server.workspace_id), json!({ "job_id": job.id, "force": q.force }))
        .await;

    Ok((StatusCode::ACCEPTED, Json(JobStarted { job_id: job.id.to_string() })))
}

#[cfg(test)]
mod tests {
    use super::valid_host;

    #[test]
    fn hosts_are_addresses_or_names() {
        assert!(valid_host("10.0.0.5") && valid_host("fe80::1") && valid_host("node-1.example.com"));
        assert!(!valid_host("") && !valid_host("a b") && !valid_host("-x.example") && !valid_host("x;y"));
    }
}
