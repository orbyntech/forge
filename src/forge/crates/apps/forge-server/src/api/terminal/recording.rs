//! The command log's record of a terminal (D-325).

use forge_command_log::NewTerminal;
use forge_core::command_log::{Outcome, SentCommand, SessionKind};
use forge_core::{LoginGrantId, RemoteRequestId, ServerId, WorkspaceId};

use crate::api::areas::RemoteState;
use crate::auth::Caller;

/// The `client` of a session opened through a node's Docker API.
pub(crate) const DOCKER_API: &str = "docker";

/// The record of an open terminal. Dropping it records the end, however the
/// session ends.
#[derive(Debug)]
pub(crate) struct Recording {
    state: RemoteState,
    id: String,
    /// Whether the node records the commands.
    pub(crate) commands: bool,
    how: Outcome,
}

/// The terminal to record.
#[derive(Debug)]
pub(crate) struct Opened<'a> {
    pub(crate) id: &'a str,
    pub(crate) workspace: WorkspaceId,
    pub(crate) server_id: ServerId,
    pub(crate) kind: SessionKind,
    pub(crate) client: &'static str,
    pub(crate) login: &'a str,
    pub(crate) container: Option<&'a str>,
    pub(crate) login_grant: Option<LoginGrantId>,
    /// The approval it uses.
    pub(crate) approval: Option<RemoteRequestId>,
    /// The one command it is opened for.
    pub(crate) sent: Option<SentCommand>,
}

impl Recording {
    pub(crate) async fn start(state: &RemoteState, caller: &Caller, o: Opened<'_>) -> Self {
        // `docker exec` over SSH: what runs inside is not seen.
        let over_ssh = o.container.is_some() && !o.login.is_empty();

        // Neither is a command sent to the Docker API.
        let over_docker = o.client == DOCKER_API;
        let commands = !over_ssh && !over_docker && state.nodes.records_commands(o.server_id).await;
        let user = &caller.session.user;
        let person = user.username.clone().or_else(|| user.email.clone()).unwrap_or_else(|| user.id.to_string());

        state
            .command_log
            .opened(NewTerminal {
                id: o.id.to_owned(),
                workspace_id: o.workspace,
                user_id: user.id,
                person,
                kind: o.kind,
                client: o.client,
                server_id: o.server_id,
                login: o.login.to_owned(),
                container: o.container.map(str::to_owned),
                recorded: commands,
                source_ip: caller.source_ip().map(str::to_owned),
                login_grant: o.login_grant,
                approval: o.approval,
                sent: o.sent,
            })
            .await;

        // What a session that is dropped half-way ended with.
        let how = Outcome { reason: "client_gone".into(), ..Outcome::default() };

        Self { state: state.clone(), id: o.id.to_owned(), commands, how }
    }

    /// How it ended. Dropping it then records this.
    pub(crate) fn finish(&mut self, how: Outcome) {
        self.how = how;
    }

    /// It never started, because of `reason`.
    pub(crate) fn unstarted(&mut self, reason: &str) {
        self.finish(Outcome { reason: reason.to_owned(), ..Outcome::default() });
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let (state, id, how) = (self.state.clone(), std::mem::take(&mut self.id), std::mem::take(&mut self.how));
        tokio::spawn(async move { state.command_log.ended(&id, &how).await });
    }
}
