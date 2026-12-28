//! Commands run through a node's Docker API, in the command history (D-334).
//!
//! `docker exec` first creates an exec and then starts it by its id. The
//! daemon is asked what the exec is, so nothing has to be remembered between
//! the two calls, and an exec created elsewhere is named as well.

use std::time::Duration;

use forge_core::Action;
use forge_core::command_log::{Outcome, SessionKind};
use forge_core::model::Server;
use forge_core::remote::TermSize;
use forge_docker::client::Target;
use serde::Deserialize;

use crate::api::areas::RemoteState;
use crate::api::terminal::{
    DOCKER_API, Gate, Keep, NOT_RECORDED, Opened, Recheck, Recording, Taped, TapedStream, ToTape, Want, command_line,
};
use crate::auth::Caller;
use crate::error::ApiResult;

const ASK: Duration = Duration::from_secs(5);
/// The size a recording starts with: a Docker client sends the real one to
/// the daemon later.
const SIZE: TermSize = TermSize { cols: 120, rows: 40 };

/// The parts of the daemon's answer to `GET /exec/{id}/json` that matter.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct Exec {
    #[serde(rename = "ContainerID")]
    container: String,
    exit_code: Option<i64>,
    process_config: Process,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Process {
    entrypoint: String,
    arguments: Vec<String>,
    tty: bool,
}

impl Exec {
    /// The command line, as a shell would read it.
    fn line(&self) -> Option<String> {
        let p = &self.process_config;

        (!p.entrypoint.is_empty()).then(|| command_line(std::iter::once(&p.entrypoint).chain(&p.arguments)))
    }
}

/// What a call to the Docker API starts.
#[derive(Debug)]
pub(super) struct Starts {
    target: Target,
    /// The exec's id; `None` for an attach, which joins what runs already.
    exec: Option<String>,
    container: String,
    line: Option<String>,
    tty: bool,
}

impl Starts {
    /// Asks the daemon. `path` is the Engine API path.
    pub(super) async fn of(target: Target, path: &str) -> Self {
        let id = id_in(path).unwrap_or("").to_owned();

        if !path.starts_with("/exec/") {
            return Self { target, exec: None, container: id, line: None, tty: true };
        }

        let e = ask(&target, &id).await;

        Self { target, exec: Some(id), line: e.line(), tty: e.process_config.tty, container: e.container }
    }

    /// Refuses what a rule holds back (D-336). A Docker client cannot be
    /// asked for a reason, nor wait for an approval.
    pub(super) async fn check(&self, state: &RemoteState, caller: &Caller, server: &Server) -> ApiResult<()> {
        let check = Recheck { state, caller, action: Action::ContainerExec, server_id: server.id, login: None };

        let want = match &self.line {
            Some(line) => Want::Command { line, words: None, tty: self.tty },
            None => Want::Shell,
        };

        Gate {
            check: &check,
            workspace: server.workspace_id,
            account: "",
            container: Some(&self.container),
            want,
            asks: false,
        }
        .free()
        .await
    }
}

/// A command or an attached program, followed to its end.
#[derive(Debug)]
pub(super) struct Watched {
    recording: Recording,
    taped: Option<Taped>,
    target: Target,
    /// The exec's id; `None` for an attach, which joins what runs already.
    exec: Option<String>,
}

/// `id` in `/exec/{id}/start` or `/containers/{id}/attach…`.
fn id_in(path: &str) -> Option<&str> {
    path.split('/').nth(2).filter(|id| !id.is_empty())
}

async fn ask(target: &Target, exec: &str) -> Exec {
    match target.get_json(&format!("/exec/{exec}/json"), ASK).await {
        // An answer in another shape: the entry then names no command.
        Ok((200, v)) => serde_json::from_value(v).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "the daemon's answer about an exec could not be read");

            Exec::default()
        }),
        Ok((status, _)) => {
            tracing::debug!(status, "the daemon does not know the exec");
            Exec::default()
        }
        Err(e) => {
            tracing::warn!(error = %e, "the daemon did not say what an exec runs");
            Exec::default()
        }
    }
}

impl Watched {
    /// Enters it in the history.
    pub(super) async fn start(state: &RemoteState, caller: &Caller, server: &Server, what: Starts) -> ApiResult<Self> {
        let Starts { target, exec, container, line, tty } = what;
        let session = hex::encode(forge_secrets::crypto::random_bytes::<16>());
        let opened = Opened {
            id: &session,
            workspace: server.workspace_id,
            server_id: server.id,
            kind: SessionKind::Container,
            client: DOCKER_API,
            login: "",
            container: (!container.is_empty()).then_some(container.as_str()),
            login_grant: None,
            approval: None,
            sent: line.map(|l| forge_command_log::sent(&l, tty)),
        };

        let mut recording = Recording::start(state, caller, opened).await;
        let to = ToTape {
            session: &session,
            workspace: server.workspace_id,
            server_id: server.id,
            size: SIZE,
            // What a rule keeps is kept only with a terminal: without one,
            // the daemon mixes its own framing into the output.
            keep: if tty { Keep::Shell } else { Keep::Nothing },
        };

        match Taped::start(state, caller, to).await {
            Ok(taped) => Ok(Self { recording, taped: Some(taped), target, exec }),
            Err(stop) => {
                recording.unstarted(NOT_RECORDED);
                Err(stop.into())
            }
        }
    }

    /// The stream, recorded where that is wanted.
    pub(super) fn tap<S>(&mut self, inner: S) -> TapedStream<S> {
        TapedStream { inner, taped: self.taped.take() }
    }

    /// It did not start, or runs on without a connection.
    pub(super) fn without_stream(mut self, reason: &str) {
        self.recording.unstarted(reason);
    }

    /// The stream ended after this many bytes each way.
    pub(super) async fn ended(mut self, bytes_in: u64, bytes_out: u64) {
        let exit = match &self.exec {
            Some(exec) => ask(&self.target, exec).await.exit_code,
            None => None,
        };

        let reason = if exit.is_some() { "exited" } else { "client_closed" };

        self.recording.finish(Outcome {
            reason: reason.into(),
            exit_status: exit.and_then(|c| u32::try_from(c).ok()),
            bytes_in,
            bytes_out,
            stdin_sha256: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_exec_is_named_from_the_daemons_answer() {
        let e: Exec = serde_json::from_value(json!({
            "ID": "e1", "Running": false, "ExitCode": 3, "ContainerID": "abc",
            "ProcessConfig": {"tty": true, "entrypoint": "sh", "arguments": ["-c", "echo a b; PGPASSWORD=hunter2 psql"]}
        }))
        .unwrap();
        let sent = forge_command_log::sent(&e.line().unwrap(), e.process_config.tty);

        assert!(sent.text.starts_with("sh -c 'echo a b; ") && sent.tty, "{}", sent.text);
        assert!(!sent.text.contains("hunter2"), "{}", sent.text);
        assert_eq!((e.container.as_str(), e.exit_code), ("abc", Some(3)));
        assert!(Exec::default().line().is_none());
    }

    #[test]
    fn the_id_is_read_from_the_path() {
        assert_eq!(id_in("/exec/e1/start"), Some("e1"));
        assert_eq!(id_in("/containers/web-1/attach/ws"), Some("web-1"));
        assert_eq!(id_in("/exec"), None);
    }
}
