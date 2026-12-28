//! Opening a terminal: the query, its controls, the command and the endpoint.

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use forge_core::login_grants::LoginUse;
use forge_core::model::SessionKind;
use forge_core::model::SshEndpoint;
use forge_core::remote::TermSize;
use forge_core::{Action, LoginGrantId, ServerId, WorkspaceId};
use forge_remote_policy::Login;
use serde::Deserialize;
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;
use forge_core::EntityRef;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TerminalQuery {
    pub login: String,
    #[serde(default = "default_cols")]
    pub cols: u32,
    #[serde(default = "default_rows")]
    pub rows: u32,
    /// The client answers `held` frames: it can ask the person for a reason
    /// and wait for an approval.
    #[serde(default)]
    pub ask: bool,
}
pub(crate) const fn default_cols() -> u32 {
    120
}
pub(crate) const fn default_rows() -> u32 {
    32
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Control {
    Auth {
        csrf: String,
    },
    Resize {
        cols: u32,
        rows: u32,
    },
    Ping {
        t: Option<f64>,
    },
    Exec {
        argv: Option<Vec<String>>,
        command: Option<String>,
        /// Run it on a pseudo-terminal of the size in the query.
        #[serde(default)]
        tty: bool,
    },
    Eof,
}

/// Longest command (after quoting) an exec session accepts.
pub(crate) const MAX_COMMAND: usize = 64 * 1024;

/// Quotes one argument for the POSIX shell.
pub(crate) fn sh_quote(arg: &str) -> String {
    let plain = !arg.is_empty() && arg.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
    if plain { arg.to_owned() } else { format!("'{}'", arg.replace('\'', "'\\''")) }
}

/// Arguments as one line a POSIX shell reads back as the same arguments.
pub(crate) fn command_line<'a>(args: impl IntoIterator<Item = &'a String>) -> String {
    args.into_iter().map(|a| sh_quote(a)).collect::<Vec<_>>().join(" ")
}

/// The command line an exec frame asks for.
pub(crate) fn exec_command(argv: Option<Vec<String>>, command: Option<String>) -> Result<String, &'static str> {
    let cmd = match (argv, command) {
        (Some(a), None) if !a.is_empty() => command_line(&a),
        (None, Some(c)) if !c.trim().is_empty() => c,
        _ => return Err("send either argv (a non-empty list) or command"),
    };

    if cmd.len() > MAX_COMMAND || cmd.contains('\0') {
        return Err("command too long or contains a NUL byte");
    }

    Ok(cmd)
}

/// Which client opens the socket. The CLI sends its bearer token in the
/// `Authorization` header; the console uses its cookie. Both at once is refused.
pub(crate) fn client_kind(caller: &Caller, headers: &HeaderMap) -> ApiResult<&'static str> {
    let bearer = crate::auth::bearer(headers).is_some();
    let cookie = crate::auth::cookie(headers, crate::auth::SESSION_COOKIE).is_some();
    if bearer && cookie {
        return Err(ApiError::bad_request("send either a bearer token or a session cookie, not both"));
    }

    Ok(if caller.session.session.kind == SessionKind::Bearer { "cli" } else { "console" })
}

pub async fn open(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    Path(id): Path<ServerId>,
    Query(q): Query<TerminalQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    // Cross-site WebSocket hijacking guard.
    if !state.origins.ok(&origin, &headers) {
        return Err(ApiError::forbidden("origin not allowed; open the console on the address you use"));
    }

    let client = client_kind(&caller, &headers)?;
    let ask = Ask { login: &q.login, action: Action::TerminalOpen, want: LoginUse::Shell };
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

    Ok(ws.max_message_size(256 * 1024).on_upgrade(move |socket| session.run(socket)))
}

/// What somebody asks to open on a node.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ask<'a> {
    pub(crate) login: &'a str,
    /// `terminal.open`, or `container.exec` for a container shell.
    pub(crate) action: Action,
    pub(crate) want: LoginUse<'a>,
}

/// What a session on a node needs.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub(crate) workspace: WorkspaceId,
    pub(crate) endpoint: SshEndpoint,
    /// The login grant that covers the account.
    pub(crate) grant: Option<LoginGrantId>,
}

/// Checks and resolves what a session needs: a valid login, the action on
/// the node, a login grant for the account, root only on node-bound nodes,
/// and the node's SSH endpoint.
pub(crate) async fn prepare(state: &Remote, caller: &Caller, id: ServerId, ask: &Ask<'_>) -> ApiResult<Prepared> {
    let Ask { login, action, want } = *ask;

    if !valid_login(login) {
        return Err(ApiError::bad_request("invalid login name"));
    }

    caller.authorize(action, EntityRef::server(id)).await?;
    let server = state.nodes.node(id).await.map_err(|_| ApiError::not_found("server not found"))?;
    let wanted = Login { user: caller.session.user.id, server: id, account: login, want };
    let grant = granted(state, caller, &wanted, action).await?;

    if privileged_login(login) && !state.nodes.node_bound(id).await {
        caller
            .audit_denied(
                action.as_str(),
                &EntityRef::server(id),
                None,
                "root on a node without node-bound certificates",
            )
            .await;
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            crate::error_codes::AGENT_UPDATE_REQUIRED,
            "this node's agent does not bind terminal certificates to the node, so a root certificate would also              work on other such nodes. Update the agent (Software → Updates → Agents), or sign in with another account",
        ));
    }

    let endpoint = match state.nodes.endpoint(id).await? {
        Some(e) => e,
        None => auto_endpoint(state, caller, &server).await?,
    };

    Ok(Prepared { workspace: server.workspace_id, endpoint, grant })
}

/// Nodes enrolled with the installer (not onboarded over SSH) have no SSH
/// endpoint yet: ask the node's own agent (mutually authenticated) for its
/// host key, and pin it with the node's address on port 22. Audited.
pub(crate) async fn auto_endpoint(
    state: &Remote,
    caller: &Caller,
    server: &forge_core::model::Server,
) -> ApiResult<SshEndpoint> {
    use forge_remote::remote_nodes::Discovery;

    let endpoint = match state.nodes.discover(caller.principal(), caller.ctx(), server).await? {
        Ok(endpoint) => endpoint,
        Err(Discovery::Unavailable) => {
            return Err(ApiError::conflict(
                "no SSH endpoint configured for this node (node → SSH / Terminal → set endpoint)",
            ));
        }
        Err(Discovery::NoHostKey) => {
            return Err(ApiError::conflict(
                "this node did not report an SSH host key (is OpenSSH installed?); set the endpoint by hand under node → SSH",
            ));
        }
    };

    caller
        .audit(
            forge_core::audit_actions::SERVER_SSH_ENDPOINT,
            &EntityRef::server(server.id),
            Some(server.workspace_id),
            json!({ "host": endpoint.host, "port": endpoint.port, "host_key": endpoint.host_key_fingerprint, "source": "agent" }),
        )
        .await;

    Ok(endpoint)
}
