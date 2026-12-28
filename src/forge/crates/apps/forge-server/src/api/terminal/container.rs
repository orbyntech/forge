//! Container shells and one-off exec, by SSH or through the agent.

use axum::Json;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use forge_core::login_grants::LoginUse;
use forge_core::remote::TermSize;
use forge_core::{Action, ServerId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;
use forge_core::EntityRef;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ContainerShellQuery {
    /// Opt in to the SSH path: connect as this account (it needs
    /// passwordless sudo for `docker`). Without it the shell runs through
    /// the agent (D-114).
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default = "default_cols")]
    pub cols: u32,
    #[serde(default = "default_rows")]
    pub rows: u32,
    /// The client answers `held` frames: it can ask the person for a reason
    /// and wait for an approval.
    #[serde(default)]
    pub ask: bool,
}

/// The fixed command a container shell runs on the node: `docker exec` into
/// `container` with bash when the image has it, else sh. `container` was
/// validated (`[A-Za-z0-9][A-Za-z0-9_.-]*`), so no quoting is needed.
#[must_use]
pub fn container_shell_command(container: &str) -> String {
    format!(
        "sudo -n docker exec -it {container} sh -c 'command -v bash >/dev/null 2>&1 && exec bash || exec sh' \
         || echo 'forge: docker exec failed (the login needs passwordless sudo and Docker on this node)' >&2"
    )
}

/// Which way a container shell goes: SSH only when `login=` asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShellPath {
    Agent,
    Ssh(String),
}

pub(crate) fn shell_path(login: Option<&str>) -> ShellPath {
    login.map_or(ShellPath::Agent, |l| ShellPath::Ssh(l.to_owned()))
}

/// A checked agent-path target: the node's workspace and the place held for
/// the shell until it registers.
pub(crate) struct AgentTarget {
    pub(crate) workspace: forge_core::WorkspaceId,
    pub(crate) reservation: forge_remote::remote_sessions::Reservation,
}

/// The audit action of a container shell opening (also its refusals).
pub(crate) const EXEC_OPEN: &str = "container.exec";

/// Refuses an agent-path shell, auditing why (`container.exec`, denied).
pub(crate) async fn refuse(
    caller: &Caller,
    id: ServerId,
    workspace: Option<forge_core::WorkspaceId>,
    e: ApiError,
) -> ApiError {
    caller.audit_denied(EXEC_OPEN, &EntityRef::server(id), workspace, &e.message).await;
    e
}

/// The agent path's checks: `container.exec`, a Linux node that is online
/// and whose agent reports `container_exec`, and the per-user and per-node
/// limits, whose place is held from here on. Refusals are audited.
pub(crate) async fn agent_shell_target(state: &Remote, caller: &Caller, id: ServerId) -> ApiResult<AgentTarget> {
    use forge_remote::container_exec::{MAX_PER_NODE, MAX_PER_USER};
    use forge_remote::remote_nodes::ContainerExec;
    use forge_remote::remote_sessions::Limits;
    caller.authorize(Action::ContainerExec, EntityRef::server(id)).await?;
    let server = state.nodes.node(id).await.map_err(|_| ApiError::not_found("server not found"))?;
    let ws = Some(server.workspace_id);

    if server.os.eq_ignore_ascii_case("windows") {
        return Err(
            refuse(caller, id, ws, ApiError::conflict("container shell is not supported on Windows nodes")).await
        );
    }

    if server.status != forge_core::model::AgentStatus::Online {
        return Err(refuse(caller, id, ws, ApiError::conflict("the node is offline")).await);
    }

    let ready = match state.nodes.container_exec(id).await? {
        ContainerExec::NoFacts => {
            Err(ApiError::conflict("the node has not reported its facts yet; try again in a minute"))
        }
        ContainerExec::Unsupported => Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            crate::error_codes::AGENT_UPDATE_REQUIRED,
            "container shells need a current agent on a Linux node whose helper is pinned: update the agent \
                 (Software → Updates → Agents), or pass `login` to use SSH",
        )),
        ContainerExec::Ready => Ok(()),
    };

    if let Err(e) = ready {
        return Err(refuse(caller, id, ws, e).await);
    }

    let limits = Limits { per_user: MAX_PER_USER, per_node: MAX_PER_NODE };
    match state.remote_sessions.reserve(SHELL_KIND, caller.session.user.id, id, limits) {
        Ok(reservation) => Ok(AgentTarget { workspace: server.workspace_id, reservation }),
        Err(r) => Err(refuse(caller, id, ws, ApiError::conflict(limit_message(r))).await),
    }
}

/// The remote-session kind of a container shell.
pub(crate) const SHELL_KIND: &str = "container";

pub(crate) fn limit_message(r: forge_remote::remote_sessions::Refusal) -> String {
    use forge_remote::remote_sessions::Refusal;

    match r {
        Refusal::PerUser(n) => format!("you already have {n} open container shells"),
        Refusal::PerNode(n) => format!("this node already has {n} open container shells"),
    }
}

/// `GET /servers/{id}/containers/{container_id}/shell?login=&cols=&rows=`:
/// a shell inside a container (WebSocket; `container.exec`).
pub async fn container_shell(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    Path((id, container_id)): Path<(ServerId, String)>,
    Query(q): Query<ContainerShellQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    if !state.origins.ok(&origin, &headers) {
        return Err(ApiError::forbidden("origin not allowed"));
    }

    if !super::containers::valid_container_id(&container_id) {
        return Err(ApiError::bad_request("invalid container id"));
    }

    let client = client_kind(&caller, &headers)?;
    let size = TermSize { cols: q.cols, rows: q.rows }.clamped();

    let login = match shell_path(q.login.as_deref()) {
        ShellPath::Ssh(login) => login,
        ShellPath::Agent => {
            let target = agent_shell_target(&state, &caller, id).await?;
            let session =
                AgentShell { state, caller, server_id: id, target, container: container_id, size, client, asks: q.ask };

            return Ok(ws.max_message_size(256 * 1024).on_upgrade(move |socket| session.run(socket)));
        }
    };

    let ask = Ask { login: &login, action: Action::ContainerExec, want: LoginUse::Shell };
    let Prepared { workspace, endpoint, grant } = prepare(&state, &caller, id, &ask).await?;
    let session = Session {
        state,
        caller,
        server_id: id,
        workspace,
        endpoint,
        login,
        grant,
        size,
        client,
        container: Some(container_id),
        asks: q.ask,
    };

    Ok(ws.max_message_size(256 * 1024).on_upgrade(move |socket| session.run(socket)))
}

/// The answer of `…/shell/check`.
#[derive(Debug, Serialize)]
pub struct ShellCheck {
    pub ok: bool,
    /// `agent` or `ssh`.
    pub path: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
}

/// `GET /servers/{id}/containers/{container_id}/shell/check?login=`: the
/// container shell's checks as plain JSON (see [`check`]).
pub async fn container_shell_check(
    State(state): State<RemoteState>,
    caller: Caller,
    Path((id, container_id)): Path<(ServerId, String)>,
    Query(q): Query<ContainerShellQuery>,
) -> ApiResult<Json<ShellCheck>> {
    if !super::containers::valid_container_id(&container_id) {
        return Err(ApiError::bad_request("invalid container id"));
    }

    let login = match shell_path(q.login.as_deref()) {
        ShellPath::Ssh(login) => login,
        ShellPath::Agent => {
            // The place is given back at once: this only checks.
            drop(agent_shell_target(&state, &caller, id).await?);
            return Ok(Json(ShellCheck { ok: true, path: "agent", host: None, port: None, login: None }));
        }
    };

    let ask = Ask { login: &login, action: Action::ContainerExec, want: LoginUse::Shell };
    let Prepared { endpoint, .. } = prepare(&state, &caller, id, &ask).await?;

    Ok(Json(ShellCheck {
        ok: true,
        path: "ssh",
        host: Some(endpoint.host),
        port: Some(endpoint.port),
        login: Some(login),
    }))
}

/// `GET /servers/{id}/exec?login=`: runs one command without a terminal
/// (WebSocket; same checks as the terminal, `terminal.open`).
pub async fn exec(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    Path(id): Path<ServerId>,
    Query(q): Query<TerminalQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    if !state.origins.ok(&origin, &headers) {
        return Err(ApiError::forbidden("origin not allowed"));
    }

    let client = client_kind(&caller, &headers)?;

    // The command comes later and is checked then.
    let ask = Ask { login: &q.login, action: Action::TerminalOpen, want: LoginUse::Undecided };
    let Prepared { workspace, endpoint, grant } = prepare(&state, &caller, id, &ask).await?;
    let size = TermSize { cols: q.cols, rows: q.rows }.clamped();
    let login = q.login;
    let session = Session {
        state,
        caller,
        server_id: id,
        workspace,
        endpoint,
        login,
        grant,
        size,
        client,
        container: None,
        asks: q.ask,
    };

    Ok(ws.max_message_size(1024 * 1024).on_upgrade(move |socket| session.run_exec(socket)))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CheckQuery {
    pub login: String,
    /// The check is for one command, which is checked when it is sent.
    #[serde(default)]
    pub exec: bool,
}

/// `GET /servers/{id}/terminal/check?login=&exec=`: the same checks as
/// opening a terminal or running a command, as plain JSON. Browsers hide why a WebSocket upgrade failed, so
/// the console calls this first to show the real reason (and to prompt for
/// step-up MFA).
pub async fn check(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<CheckQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let want = if q.exec { LoginUse::Undecided } else { LoginUse::Shell };
    let ask = Ask { login: &q.login, action: Action::TerminalOpen, want };
    let Prepared { endpoint, .. } = prepare(&state, &caller, id, &ask).await?;

    Ok(Json(json!({ "ok": true, "host": endpoint.host, "port": endpoint.port })))
}
