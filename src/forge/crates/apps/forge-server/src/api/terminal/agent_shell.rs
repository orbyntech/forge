//! A container shell run through the node agent.

use std::time::Instant;

use axum::extract::ws::WebSocket;
use forge_core::remote::{ShellWriter, TermSize};
use forge_core::{Action, ServerId};
use serde::Serialize;
use serde_json::json;

use crate::api::areas::RemoteState;
use crate::api::audit_value::audit_value;
use crate::auth::Caller;

use super::*;
use forge_core::EntityRef;

/// A container shell through the agent link (D-114).
pub(crate) struct AgentShell {
    pub(crate) state: RemoteState,
    pub(crate) caller: Caller,
    pub(crate) server_id: ServerId,
    /// The node's workspace and the place held under the limits.
    pub(crate) target: AgentTarget,
    pub(crate) container: String,
    pub(crate) size: TermSize,
    /// `console` or `cli`.
    pub(crate) client: &'static str,
    /// Whether the client can answer when a rule holds it back.
    pub(crate) asks: bool,
}

/// What `container.exec` records for an agent-path shell.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ExecOpened<'a> {
    pub(crate) container: &'a str,
    pub(crate) client: &'static str,
    pub(crate) session: &'a str,
    pub(crate) path: &'static str,
    pub(crate) recording: bool,
    #[serde(flatten)]
    pub(crate) passed: &'a Passed,
}

/// What `container.exec_close` records.
#[derive(Debug, Serialize)]
pub(crate) struct ExecClosed<'a> {
    #[serde(flatten)]
    pub(crate) opened: ExecOpened<'a>,
    pub(crate) duration_secs: u64,
    pub(crate) bytes_in: u64,
    pub(crate) bytes_out: u64,
    pub(crate) reason: &'a str,
    pub(crate) exit_code: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<&'a str>,
}

impl AgentShell {
    pub(crate) async fn run(self, mut socket: WebSocket) {
        self.shell(&mut socket).await;
        hang_up(socket).await;
    }

    async fn shell(self, socket: &mut WebSocket) {
        use forge_remote::container_exec::{OpenRequest, ShellEnd};
        let resource = EntityRef::server(self.server_id);
        let workspace = Some(self.target.workspace);

        if !authenticate(&self.caller, socket).await {
            self.caller.audit_denied(EXEC_OPEN, &resource, workspace, "missing or invalid CSRF token").await;
            return;
        }

        let recheck = Recheck {
            state: &self.state,
            caller: &self.caller,
            action: Action::ContainerExec,
            server_id: self.server_id,
            login: None,
        };
        let gate = Gate {
            check: &recheck,
            workspace: self.target.workspace,
            account: "",
            container: Some(&self.container),
            want: Want::Shell,
            asks: self.asks,
        };

        let passed = match gate.pass(socket).await {
            Ok(passed) => passed,
            Err(stop) => return stop.tell(socket).await,
        };

        let n = NewRemote { server_id: self.server_id, login: "agent", kind: SHELL_KIND, client: self.client };
        let mut reg = register(&self.state, &self.caller, &n);

        // The registration holds the place now; check again, so that no
        // path around the reservation can pass the limit.
        drop(self.target.reservation);
        let (mine, on_node) =
            self.state.remote_sessions.count_open(SHELL_KIND, self.caller.session.user.id, self.server_id);

        let over = if mine > forge_remote::container_exec::MAX_PER_USER {
            Some(forge_remote::remote_sessions::Refusal::PerUser(forge_remote::container_exec::MAX_PER_USER))
        } else if on_node > forge_remote::container_exec::MAX_PER_NODE {
            Some(forge_remote::remote_sessions::Refusal::PerNode(forge_remote::container_exec::MAX_PER_NODE))
        } else {
            None
        };

        if let Some(r) = over {
            let m = limit_message(r);
            self.caller.audit_denied(EXEC_OPEN, &resource, workspace, &m).await;
            let _ = send_status(socket, json!({"type": "error", "message": m})).await;

            return;
        }

        let mut recording = Recording::start(
            &self.state,
            &self.caller,
            Opened {
                id: &reg.id,
                workspace: self.target.workspace,
                server_id: self.server_id,
                kind: forge_core::command_log::SessionKind::Container,
                client: self.client,
                login: "",
                container: Some(&self.container),
                login_grant: None,
                approval: passed.approval,
                sent: None,
            },
        )
        .await;

        let to = ToTape {
            session: &reg.id,
            workspace: self.target.workspace,
            server_id: self.server_id,
            size: self.size,
            keep: Keep::Shell,
        };

        let mut taped = match Taped::start(&self.state, &self.caller, to).await {
            Ok(taped) => taped,
            Err(stop) => {
                recording.unstarted(NOT_RECORDED);
                return stop.tell(socket).await;
            }
        };

        if let Err(stop) = gate.claim(&passed, &reg.id).await {
            recording.unstarted(REFUSED);
            return stop.tell(socket).await;
        }

        let started = Instant::now();
        let opened = ExecOpened {
            container: &self.container,
            client: self.client,
            session: &reg.id,
            path: "agent",
            recording: taped.active(),
            passed: &passed,
        };

        if let Err(e) = self.caller.audit_first(EXEC_OPEN, &resource, workspace, audit_value(&opened)).await {
            recording.unstarted(NOT_AUDITED);
            return refuse_unaudited(socket, &e).await;
        }

        let request = OpenRequest {
            session: reg.id.clone(),
            server_id: self.server_id,
            container: self.container.clone(),
            size: self.size,
            principal: self.caller.principal().to_string(),
            lifetime: MAX_LIFETIME,
        };

        let (mut how, end) = match self.state.container_shells.open(&request).await {
            Ok(shell) => {
                let ready = json!({"type": "ready", "container": self.container, "session": reg.id, "path": "agent",
                                   "recorded": recording.commands, "recording": taped.active()});

                if !send_status(socket, ready).await || !taped.tell(socket, None).await {
                    shell.writer.close().await;
                    return;
                }

                let end = shell.end.clone();
                let how = relay(
                    socket,
                    Box::new(shell.reader),
                    Box::new(shell.writer),
                    &recheck,
                    passed.until(&self.state),
                    &mut reg.revoked,
                    &mut taped,
                )
                .await;
                let end = end.lock().ok().and_then(|e| e.clone());
                (how, end)
            }
            Err(e) => {
                let _ = send_status(socket, json!({"type": "error", "message": e.to_string()})).await;
                (not_connected(), Some(ShellEnd::Error(e.to_string())))
            }
        };

        let (exit_code, error) = match &end {
            Some(ShellEnd::Exit(c)) => (Some(*c), None),
            Some(ShellEnd::Error(m)) => (None, Some(m.as_str())),
            None => (None, None),
        };

        if how.reason != CONNECT_FAILED
            && let Some(m) = error
        {
            let _ = send_status(socket, json!({"type": "error", "message": m})).await;
        }

        let _ = send_status(socket, json!({"type": "closed", "reason": how.reason, "exit_code": exit_code})).await;
        let closed = ExecClosed {
            opened,
            duration_secs: started.elapsed().as_secs(),
            bytes_in: how.bytes_in,
            bytes_out: how.bytes_out,
            reason: &how.reason,
            exit_code,
            error,
        };
        self.caller
            .audit(forge_core::audit_actions::CONTAINER_EXEC_CLOSE, &resource, workspace, audit_value(&closed))
            .await;
        how.exit_status = exit_code.and_then(|c| u32::try_from(c).ok());
        recording.finish(how);
    }
}
