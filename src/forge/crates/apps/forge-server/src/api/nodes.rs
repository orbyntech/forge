//! Node onboarding: SSH probe, assisted onboarding, manual installer,
//! agent downloads, and metadata for vaulted credentials.

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_core::model::SecretRecord;
use forge_core::*;
use forge_nodes::onboarding::{Onboard, Onboarded};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::auth::Ws;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::{NodeUrls, RequestOrigin};
use forge_nodes::install::{InstallParams, render_script};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ProbeRequest {
    pub host: String,
    #[serde(default = "forge_nodes::onboarding::default_port")]
    pub port: u16,
}

/// Step 1: fetch the host key so the user can confirm it. No credential is sent.
pub async fn probe(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<ProbeRequest>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::NodeOnboard, state.onboarding.scope(ws, None).await?).await?;
    let (host, info) = state.onboarding.probe(&req.host, req.port).await?;

    Ok(Json(json!({ "host": host, "port": req.port, "host_key": info })))
}

/// Step 2: seal the credential in the vault and start `node.bootstrap`.
pub async fn onboard(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
    origin: RequestOrigin,
    Json(req): Json<forge_nodes::onboarding::OnboardRequest>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let scope = state.onboarding.scope(ws, req.cluster_id).await?;
    caller.authorize(Action::NodeOnboard, scope.clone()).await?;

    if let Some(e) = req.environment_id {
        state.onboarding.check_environment(ws, e).await?;

        // As for an enrollment token into that environment.
        caller.authorize(Action::ServerEnroll, EntityRef::new(EntityKind::Environment, e)).await?;
    }

    let keep_credential = req.keep_credential;
    let Onboarded { job, target } = state
        .onboarding
        .onboard(Onboard {
            workspace: ws,
            scope,
            request: req,
            // The addresses the node is told to use: the one the administrator
            // reached Forge on (D-167), never a localhost default.
            urls: NodeUrls::from_state(&state, &origin).into(),
            principal: caller.principal(),
            context: caller.ctx(),
        })
        .await?;

    caller
        .audit(
            forge_core::audit_actions::NODE_ONBOARD,
            &EntityRef::new(EntityKind::Workspace, ws),
            Some(ws),
            json!({ "target": format!("{}@{}:{}", target.username, target.host, target.port), "job_id": job.id, "host_key": target.host_key_fingerprint, "keep_credential": keep_credential }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(json!({ "job": job }))))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct InstallQuery {
    #[serde(default)]
    pub hostname: Option<String>,
    /// Terminal account to create (D-078).
    #[serde(default)]
    pub terminal_account: Option<String>,
    /// `1` or `true`: passwordless sudo for that account.
    #[serde(default)]
    pub terminal_account_sudo: Option<String>,
}

/// `GET /install.sh` — the manual installer (public; contains no secrets).
/// Its URLs come from the address the node fetched it from (D-167), so
/// each network's nodes use an address they can reach.
pub async fn install_script(
    State(state): State<NodesState>,
    origin: RequestOrigin,
    Query(q): Query<InstallQuery>,
) -> ApiResult<Response> {
    let hostname =
        // An empty value is no override (the enroll call would refuse `--hostname ''`).
        q.hostname.filter(|h| {
            !h.is_empty() && h.len() <= 63 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        });
    let account = forge_nodes::onboarding::terminal_account(q.terminal_account.as_deref())?;
    let sudo = account.is_some() && matches!(q.terminal_account_sudo.as_deref(), Some("1" | "true"));
    let urls = NodeUrls::from_state(&state, &origin);
    let body = render_script(
        &state.dist,
        &InstallParams {
            forge_url: &urls.forge_url,
            agent_url: &urls.agent_url,
            token: None,
            hostname: hostname.as_deref(),
            ssh_user_ca: Some(&state.ssh_ca.public_openssh()),
            terminal_account: account.as_deref(),
            terminal_account_sudo: sudo,
        },
    );

    Ok(([(header::CONTENT_TYPE, "text/x-shellscript; charset=utf-8")], SCRIPT_CACHE_HEADERS, body).into_response())
}

/// The installers embed the address they were fetched from: never cache
/// them, and key any cache that ignores `no-store` on those headers.
const SCRIPT_CACHE_HEADERS: [(header::HeaderName, &str); 2] =
    [(header::CACHE_CONTROL, "no-store"), (header::VARY, "Host, X-Forwarded-Host, X-Forwarded-Proto")];

/// Bytes read per chunk of an agent download.
const DOWNLOAD_CHUNK: usize = 64 * 1024;

/// `GET /agent/download/{os}/{arch}/{binary}` — agent binaries (public).
pub async fn download(
    State(state): State<NodesState>,
    Path((os, arch, bin)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let (path, sum) = state.dist.binary(&os, &arch, &bin).ok_or_else(|| ApiError::not_found("no such agent build"))?;

    // Public and large: streamed in chunks, and only so many at once.
    let permit = state.downloads.clone().try_acquire_owned().map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            crate::error_codes::BUSY,
            "too many downloads; try again shortly",
        )
    })?;
    let file = tokio::fs::File::open(&path).await.map_err(DomainError::internal)?;
    let len = file.metadata().await.map_err(DomainError::internal)?.len();
    let stream = futures::stream::unfold((file, permit), |(mut file, permit)| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; DOWNLOAD_CHUNK];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), (file, permit)))
            }
            Err(e) => Some((Err(e), (file, permit))),
        }
    });
    let mut resp = Response::new(Body::from_stream(stream));
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));

    if let Ok(v) = HeaderValue::from_str(&format!("sha256={sum}")) {
        h.insert("x-checksum", v);
    }

    Ok(resp)
}

/// `GET /install.ps1` — the Windows node installer (public, like
/// `install.sh`; D-079). It carries no token: run it with
/// `$env:FORGE_ENROLL_TOKEN` set.
pub async fn install_ps1(State(state): State<NodesState>, origin: RequestOrigin) -> Response {
    let urls = NodeUrls::from_state(&state, &origin);
    let body = forge_nodes::install::render_ps1(&state.dist, &urls.forge_url, &urls.agent_url);

    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], SCRIPT_CACHE_HEADERS, body).into_response()
}

/// `GET /workspaces/{ws}/onboarding` — what the UI needs for the manual path.
pub async fn onboarding_info(
    State(state): State<NodesState>,
    caller: Caller,
    origin: RequestOrigin,
    Ws(ws): Ws,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::ServerEnroll, EntityRef::new(EntityKind::Workspace, ws)).await?;
    let urls = NodeUrls::from_state(&state, &origin);
    let url = urls.forge_url.as_str();

    Ok(Json(json!({
        "agents_available": state.dist.available(),
        "install_url": format!("{url}/install.sh"),
        "agent_url": urls.agent_url,
        "linux": format!("curl -fsSL {url}/install.sh | sudo FORGE_ENROLL_TOKEN='<token>' sh"),
        "windows_available": state.dist.windows_available(),
        "windows": format!("$env:FORGE_ENROLL_TOKEN = '<token>'; irm {url}/install.ps1 | iex"),
    })))
}

/// Vaulted credential metadata (never the secret itself).
pub async fn list_secrets(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<Vec<SecretRecord>>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::new(EntityKind::Workspace, ws)).await?;
    Ok(Json(state.secrets.list_secrets(ws).await?))
}

pub async fn delete_secret(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<SecretId>,
) -> ApiResult<StatusCode> {
    let rec = state.secrets.get_secret(id).await?.ok_or_else(|| ApiError::not_found("secret not found"))?;
    caller.authorize(Action::WorkspaceManage, EntityRef::new(EntityKind::Workspace, rec.workspace_id)).await?;
    state.secrets.delete_secret(id).await?;
    caller
        .audit(
            forge_core::audit_actions::SECRET_DELETE,
            &EntityRef::new(EntityKind::Workspace, rec.workspace_id),
            Some(rec.workspace_id),
            json!({ "secret_id": id, "label": rec.label }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
