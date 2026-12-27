//! `forge sessions`: open terminal and exec sessions, and the record of past
//! ones.

use clap::Subcommand;
use serde_json::json;

use super::history::{self, CommandArgs, HistoryArgs};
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
    /// Terminals that were opened, newest first (needs audit.read, or
    /// `--mine`).
    History(HistoryArgs),
    /// Commands run in terminals, newest first (needs audit.read, or
    /// `--mine`).
    Commands(CommandArgs),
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
        SessionsCmd::Revoke { id, yes } => {
            confirm_delete(g, &DeletePrompt { what: &format!("End session {id}?"), expected: &id, yes })?;
            let v = api.post(&format!("/api/v1/terminal-sessions/{}/revoke", enc(&id)), &json!({})).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
    }
}
