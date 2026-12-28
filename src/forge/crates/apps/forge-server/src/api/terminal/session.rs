//! A terminal session over SSH: authentication, rechecks and the frames.

use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use forge_core::command_log::{Outcome, SentCommand, SessionKind};
use forge_core::login_grants::LoginUse;
use forge_core::model::SessionKind as SignInKind;
use forge_core::model::SshEndpoint;
use forge_core::remote::{RemoteAuth, RemoteTarget, ShellReader, ShellWriter, TermSize};
use forge_core::{Action, LoginGrantId, RemoteRequestId, ServerId};
use forge_identity::IdentityService;
use forge_remote_policy::Login;
use serde::Serialize;
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::ApiError;

use super::*;
use forge_core::EntityRef;

pub(crate) struct Session {
    pub(crate) state: RemoteState,
    pub(crate) caller: Caller,
    pub(crate) server_id: ServerId,
    pub(crate) workspace: forge_core::WorkspaceId,
    pub(crate) endpoint: SshEndpoint,
    pub(crate) login: String,
    /// The login grant that covers the account; `None` while grants only
    /// report and none does.
    pub(crate) grant: Option<LoginGrantId>,
    pub(crate) size: TermSize,
    /// `console` or `cli`.
    pub(crate) client: &'static str,
    /// A container shell (`docker exec` into this container) instead of a
    /// login shell on the node.
    pub(crate) container: Option<String>,
    /// Whether the client can answer when a rule holds it back.
    pub(crate) asks: bool,
}

pub(crate) async fn send_status(socket: &mut WebSocket, v: serde_json::Value) -> bool {
    socket.send(Message::Text(v.to_string().into())).await.is_ok()
}

/// How long a client has to answer the close.
const HANG_UP: Duration = Duration::from_secs(3);

/// Closes the connection once the client has everything. Closing at once,
/// with something of the client's unread, would reset it and lose the last
/// frames: the exit status and why it ended.
pub(crate) async fn hang_up(mut socket: WebSocket) {
    if socket.send(Message::Close(None)).await.is_err() {
        return;
    }

    let answered = async { while let Some(Ok(_)) = socket.recv().await {} };
    let _ = tokio::time::timeout(HANG_UP, answered).await;
}

/// The last frames of a session that never started.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Ending<'a> {
    /// `code` is stable, such as `approval_denied`.
    Error {
        message: &'a str,
        code: &'a str,
    },
    Closed {
        reason: &'static str,
    },
}

/// Ends a session that never started.
pub(crate) async fn end_unstarted(socket: &mut WebSocket, e: &ApiError, reason: &'static str) {
    for frame in [Ending::Error { message: &e.message, code: e.code }, Ending::Closed { reason }] {
        let _ = send_status(socket, audit_value(&frame)).await;
    }
}

/// The reason of a session that nothing would show had started.
pub(crate) const NOT_AUDITED: &str = "not_audited";

/// Ends a session that never started, because nothing would show it did.
pub(crate) async fn refuse_unaudited(socket: &mut WebSocket, e: &ApiError) {
    end_unstarted(socket, e, NOT_AUDITED).await;
}

/// Cookie sessions prove the console with a CSRF token in the first frame
/// (cookies alone must not open a shell). Bearer sessions (the CLI) sent
/// their token in the `Authorization` header and skip it.
pub(crate) async fn authenticate(caller: &Caller, socket: &mut WebSocket) -> bool {
    if caller.session.session.kind == SignInKind::Bearer {
        return true;
    }

    let authed = match tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(t)))) => match serde_json::from_str::<Control>(&t) {
            Ok(Control::Auth { csrf }) => IdentityService::verify_csrf(&caller.session, Some(&csrf)),
            _ => false,
        },
        _ => false,
    };

    if !authed {
        let _ = send_status(socket, json!({"type": "error", "message": "missing or invalid CSRF token"})).await;
    }

    authed
}

/// What a new session registers as.
pub(crate) struct NewRemote<'a> {
    pub(crate) server_id: ServerId,
    pub(crate) login: &'a str,
    pub(crate) kind: &'static str,
    pub(crate) client: &'static str,
}

pub(crate) fn register(
    state: &Remote,
    caller: &Caller,
    n: &NewRemote<'_>,
) -> forge_remote::remote_sessions::Registration {
    let u = &caller.session.user;
    state.remote_sessions.register(forge_remote::remote_sessions::NewSession {
        user_id: u.id,
        user: u.username.clone().or_else(|| u.email.clone()).unwrap_or_else(|| u.id.to_string()),
        server_id: n.server_id,
        login: n.login.to_owned(),
        kind: n.kind,
        client: n.client,
        started_at: state.clock.now(),
        credential: caller.sign_in().clone(),
    })
}

/// Longest command shown in the audit log, in characters. The history keeps
/// more of it.
const AUDITED_COMMAND: usize = 1_000;

/// What `terminal.exec` records: the command with secrets masked, and the
/// length and hash of the whole when it was cut.
#[derive(Debug, Serialize)]
struct ExecAudit<'a> {
    login: &'a str,
    host: &'a str,
    port: u16,
    client: &'static str,
    session: &'a str,
    command: String,
    command_truncated: bool,
    command_length: u64,
    command_sha256: &'a str,
    login_grant: Option<LoginGrantId>,
    tty: bool,
    #[serde(flatten)]
    passed: &'a Passed,
}

/// What `terminal.exec_close` records.
#[derive(Debug, Serialize)]
struct ExecEnd<'a> {
    #[serde(flatten)]
    started: ExecAudit<'a>,
    duration_secs: u64,
    #[serde(flatten)]
    how: &'a Outcome,
}

/// The reason of a session whose approval could not be used.
pub(crate) const REFUSED: &str = "refused";
/// The reason of a session that did not reach the node.
pub(crate) const CONNECT_FAILED: &str = "connect_failed";

pub(crate) fn not_connected() -> Outcome {
    Outcome { reason: CONNECT_FAILED.into(), ..Outcome::default() }
}

/// What allows a session.
#[derive(Debug, Clone, Copy)]
struct By {
    grant: Option<LoginGrantId>,
    approval: Option<RemoteRequestId>,
}

impl Session {
    pub(crate) async fn authenticate(&self, socket: &mut WebSocket) -> bool {
        authenticate(&self.caller, socket).await
    }

    fn wanted<'a>(&'a self, want: LoginUse<'a>) -> Login<'a> {
        Login { user: self.caller.session.user.id, server: self.server_id, account: &self.login, want }
    }

    pub(crate) fn recheck<'a>(&'a self, want: LoginUse<'a>) -> Recheck<'a> {
        Recheck {
            state: &self.state,
            caller: &self.caller,
            action: self.action(),
            server_id: self.server_id,
            login: Some(self.wanted(want)),
        }
    }

    /// The action this session keeps needing: `container.exec` for a
    /// container shell, `terminal.open` otherwise.
    pub(crate) fn action(&self) -> Action {
        if self.container.is_some() { Action::ContainerExec } else { Action::TerminalOpen }
    }

    fn gate<'a>(&'a self, check: &'a Recheck<'a>, want: Want<'a>) -> Gate<'a> {
        Gate {
            check,
            workspace: self.workspace,
            account: &self.login,
            container: self.container.as_deref(),
            want,
            asks: self.asks,
        }
    }

    pub(crate) fn register(&self, kind: &'static str) -> forge_remote::remote_sessions::Registration {
        let n = NewRemote { server_id: self.server_id, login: &self.login, kind, client: self.client };
        register(&self.state, &self.caller, &n)
    }

    fn session_kind(&self) -> SessionKind {
        if self.container.is_some() { SessionKind::Container } else { SessionKind::Terminal }
    }

    async fn recording(&self, id: &str, by: By, sent: Option<SentCommand>) -> Recording {
        let opened = Opened {
            id,
            workspace: self.workspace,
            server_id: self.server_id,
            kind: if sent.is_some() { SessionKind::Exec } else { self.session_kind() },
            client: self.client,
            login: &self.login,
            container: self.container.as_deref(),
            login_grant: by.grant,
            approval: by.approval,
            sent,
        };

        Recording::start(&self.state, &self.caller, opened).await
    }

    pub(crate) async fn run(self, mut socket: WebSocket) {
        self.shell(&mut socket).await;
        hang_up(socket).await;
    }

    async fn shell(self, socket: &mut WebSocket) {
        if !self.authenticate(socket).await {
            return;
        }

        let (kind, opened, closed) = match self.container {
            Some(_) => ("container", "container.exec", "container.exec_close"),
            None => ("terminal", "terminal.open", "terminal.close"),
        };

        let check = self.recheck(LoginUse::Shell);
        let gate = self.gate(&check, Want::Shell);

        let passed = match gate.pass(socket).await {
            Ok(passed) => passed,
            Err(stop) => return stop.tell(socket).await,
        };

        let mut reg = self.register(kind);
        let by = By { grant: self.grant, approval: passed.approval };
        let mut recording = self.recording(&reg.id, by, None).await;

        if let Err(stop) = gate.claim(&passed, &reg.id).await {
            recording.unstarted(REFUSED);
            return stop.tell(socket).await;
        }

        let started = Instant::now();
        let resource = EntityRef::server(self.server_id);
        let mut details = json!({
            "login": self.login, "host": self.endpoint.host, "port": self.endpoint.port,
            "client": self.client, "session": reg.id, "login_grant": self.grant,
        });

        if let Some(c) = &self.container {
            details["container"] = json!(c);
        }

        // Flat, as in the entry of a command.
        if let (Some(d), serde_json::Value::Object(p)) = (details.as_object_mut(), audit_value(&passed)) {
            d.extend(p);
        }

        if let Err(e) = self.caller.audit_first(opened, &resource, Some(self.workspace), details.clone()).await {
            recording.unstarted(NOT_AUDITED);
            return refuse_unaudited(socket, &e).await;
        }

        let how = match self.connect(&reg.id).await {
            Ok((reader, writer)) => {
                let ready = json!({"type": "ready", "login": self.login, "host": self.endpoint.host, "session": reg.id,
                           "recorded": recording.commands});

                if !send_status(socket, ready).await {
                    writer.close().await;
                    return;
                }

                relay(socket, reader, writer, &check, passed.until(&self.state), &mut reg.revoked).await
            }
            Err(e) => {
                let _ = send_status(socket, json!({"type": "error", "message": e.to_string()})).await;
                not_connected()
            }
        };

        let _ = send_status(socket, json!({"type": "closed", "reason": how.reason})).await;
        let mut end = details;
        end["duration_secs"] = json!(started.elapsed().as_secs());
        end["bytes_in"] = json!(how.bytes_in);
        end["bytes_out"] = json!(how.bytes_out);
        end["reason"] = json!(how.reason);
        recording.finish(how);
        self.caller.audit(closed, &resource, Some(self.workspace), end).await;
    }

    pub(crate) async fn connect(
        &self,
        session: &str,
    ) -> forge_core::DomainResult<(Box<dyn ShellReader>, Box<dyn ShellWriter>)> {
        let remote = self.remote(session).await?;

        // The shell keeps its channel; the session handle is moved into a
        // background holder so the connection lives as long as the shell.
        let (reader, writer) = match &self.container {
            Some(c) => remote.shell_command("xterm-256color", self.size, &container_shell_command(c)).await?,
            None => remote.shell("xterm-256color", self.size).await?,
        };

        Ok((Box::new(Holder { inner: reader, _session: remote }), writer))
    }

    /// An SSH connection to the node as `login`, with a fresh short-lived certificate.
    /// The certificate names the terminal session, which is how the node
    /// knows whose commands it records (D-325).
    pub(crate) async fn remote(
        &self,
        session: &str,
    ) -> forge_core::DomainResult<Box<dyn forge_core::remote::RemoteSession>> {
        let key_id = format!("forge:{}:{}:{session}", self.caller.principal(), self.server_id);

        // A node that reports node-bound certificates gets one only it
        // accepts (D-069); older nodes still take the bare login, never root.
        let bound = self.state.nodes.node_bound(self.server_id).await;
        if privileged_login(&self.login) && !bound {
            return Err(forge_core::DomainError::Denied("root needs node-bound certificates: update the agent".into()));
        }

        let principal = cert_principal(&self.server_id.to_string(), &self.login, bound);
        let cert = self.state.ssh_ca.issue(&principal, &key_id, CERT_TTL)?;
        let target = RemoteTarget {
            host: self.endpoint.host.clone(),
            port: self.endpoint.port,
            username: self.login.clone(),
            host_key_fingerprint: self.endpoint.host_key_fingerprint.clone(),
        };
        let auth = RemoteAuth::Certificate { key_openssh: cert.key_openssh, cert_openssh: cert.cert_openssh };

        self.state.ssh.connect(&target, &auth).await
    }

    pub(crate) async fn run_exec(self, mut socket: WebSocket) {
        self.command(&mut socket).await;
        hang_up(socket).await;
    }

    async fn command(self, socket: &mut WebSocket) {
        if !self.authenticate(socket).await {
            return;
        }

        // The command comes next.
        let command = match tokio::time::timeout(AUTH_TIMEOUT, socket.recv()).await {
            Ok(Some(Ok(Message::Text(t)))) => match serde_json::from_str::<Control>(&t) {
                Ok(Control::Exec { argv, command, tty }) => exec_command(argv.clone(), command).map(|c| (c, argv, tty)),
                _ => Err("the first frame must be {\"type\":\"exec\",…}"),
            },
            _ => Err("no command received"),
        };

        let (command, words, tty) = match command {
            Ok(c) => c,
            Err(m) => {
                let _ = send_status(socket, json!({"type": "error", "message": m})).await;
                return;
            }
        };

        let wanted = self.wanted(LoginUse::Command(&command));

        let grant = match granted(&self.state, &self.caller, &wanted, Action::TerminalOpen).await {
            Ok(grant) => grant,
            Err(e) => return end_unstarted(socket, &e, crate::error_codes::LOGIN_NOT_GRANTED).await,
        };

        let check = self.recheck(LoginUse::Command(&command));
        let gate = self.gate(&check, Want::Command { line: &command, words: words.as_deref(), tty });

        let mut passed = match gate.pass(socket).await {
            Ok(passed) => passed,
            Err(stop) => return stop.tell(socket).await,
        };

        let input = passed.input.take();
        let mut reg = self.register("exec");
        let sent = forge_command_log::sent(&command, tty);
        let by = By { grant, approval: passed.approval };
        let mut recording = self.recording(&reg.id, by, Some(sent.clone())).await;

        if let Err(stop) = gate.claim(&passed, &reg.id).await {
            recording.unstarted(REFUSED);
            return stop.tell(socket).await;
        }

        let started = Instant::now();
        let resource = EntityRef::server(self.server_id);
        let shown: String = sent.text.chars().take(AUDITED_COMMAND).collect();
        let details = ExecAudit {
            login: &self.login,
            host: &self.endpoint.host,
            port: self.endpoint.port,
            client: self.client,
            session: &reg.id,
            command_truncated: sent.truncated || shown.len() < sent.text.len(),
            command: shown,
            command_length: sent.length,
            command_sha256: &sent.sha256,
            login_grant: grant,
            tty,
            passed: &passed,
        };
        let audited = self
            .caller
            .audit_first(
                forge_core::audit_actions::TERMINAL_EXEC,
                &resource,
                Some(self.workspace),
                audit_value(&details),
            )
            .await;

        if let Err(e) = audited {
            recording.unstarted(NOT_AUDITED);
            return refuse_unaudited(socket, &e).await;
        }

        let opened = async {
            let remote = self.remote(&reg.id).await?;

            let (reader, writer) = if tty {
                remote.exec_tty("xterm-256color", self.size, &command).await?
            } else {
                remote.exec_stream(&command).await?
            };

            Ok::<_, forge_core::DomainError>((remote, reader, writer))
        };

        let opened = opened.await;

        let how = match opened {
            Ok((_remote, reader, writer)) => {
                if !send_status(socket, json!({"type": "ready", "session": reg.id})).await {
                    writer.close().await;
                    return;
                }

                relay_exec(socket, reader, writer, &check, input, &mut reg.revoked).await
            }
            Err(e) => {
                let _ = send_status(socket, json!({"type": "error", "message": e.to_string()})).await;
                not_connected()
            }
        };

        let _ = send_status(socket, json!({"type": "closed", "reason": how.reason})).await;
        let end = ExecEnd { started: details, duration_secs: started.elapsed().as_secs(), how: &how };
        self.caller
            .audit(forge_core::audit_actions::TERMINAL_EXEC_CLOSE, &resource, Some(self.workspace), audit_value(&end))
            .await;
        recording.finish(how);
    }
}
