//! The command log's record of a terminal (D-325).

use forge_command_log::NewTerminal;
use forge_core::command_log::SessionKind;
use forge_core::{ServerId, WorkspaceId};

use crate::api::areas::RemoteState;
use crate::auth::Caller;

/// The record of an open terminal. Dropping it records the end, however the
/// session ends.
#[derive(Debug)]
pub(crate) struct Recording {
    state: RemoteState,
    id: String,
    /// Whether the node records the commands.
    pub(crate) commands: bool,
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
}

impl Recording {
    pub(crate) async fn start(state: &RemoteState, caller: &Caller, o: Opened<'_>) -> Self {
        // `docker exec` over SSH: what runs inside is not seen.
        let over_ssh = o.container.is_some() && !o.login.is_empty();
        let commands = !over_ssh && state.nodes.records_commands(o.server_id).await;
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
            })
            .await;

        Self { state: state.clone(), id: o.id.to_owned(), commands }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let (state, id) = (self.state.clone(), std::mem::take(&mut self.id));
        tokio::spawn(async move { state.command_log.ended(&id).await });
    }
}
