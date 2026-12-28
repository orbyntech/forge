//! `forge sessions`: open terminal and exec sessions, and the record of past
//! ones.

use clap::Subcommand;
use serde_json::json;

use super::history::{self, CommandArgs, SessionArgs};
use super::replay::{self, RecordingsArgs, ReplayArgs};
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

#[derive(Subcommand, Debug)]
pub enum SessionsCmd {
    /// Your open terminal and exec sessions (`--all`: everyone's, user.manage).
    List {
        /// Everyone's sessions (needs user.manage).
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        paging: out::PageArgs,
    },
    /// Terminals that were opened, newest first (needs remote.history, or
    /// `--mine`).
    History(SessionArgs),
    /// Commands run in terminals, newest first (needs remote.history, or
    /// `--mine`).
    Commands(CommandArgs),
    /// Play the recording of a session, or save it (needs remote.replay, MFA).
    Replay(ReplayArgs),
    /// Show or change which sessions are recorded.
    Recordings(RecordingsArgs),
    /// End an open session within a second.
    Revoke {
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn sessions(g: &Global, cmd: SessionsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        SessionsCmd::List { all, paging } => {
            let v =
                api.get(if all { "/api/v1/terminal-sessions?all=true" } else { "/api/v1/terminal-sessions" }).await?;
            let cols: &[Col] = &[
                ("ID", "/id"),
                ("USER", "/user"),
                ("NODE", "/server_id"),
                ("LOGIN", "/login"),
                ("KIND", "/kind"),
                ("CLIENT", "/client"),
                ("STARTED", "/started_at"),
            ];
            out::list_value(g.output, v, "/sessions", Some(cols), paging);
            Ok(())
        }
        SessionsCmd::History(a) => history::sessions(g, &mut api, a).await,
        SessionsCmd::Commands(a) => history::commands(g, &mut api, a).await,
        SessionsCmd::Replay(a) => replay::replay(&mut api, a).await,
        SessionsCmd::Recordings(a) => replay::recordings(g, &mut api, a).await,
        SessionsCmd::Revoke { id, yes } => {
            confirm_delete(g, &DeletePrompt { what: &format!("End session {id}?"), expected: &id, yes })?;
            let v = api.post(&format!("/api/v1/terminal-sessions/{}/revoke", enc(&id)), &json!({})).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
    }
}
