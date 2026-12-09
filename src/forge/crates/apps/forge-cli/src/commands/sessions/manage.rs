//! `forge sessions`: open terminal and exec sessions.

use clap::Subcommand;
use serde_json::json;

use crate::error::Result;
use crate::out::{self, Col};
use crate::support::confirm;
use crate::support::lookup::enc;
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
    /// End an open session within a second.
    Revoke {
        id: String,
        #[arg(long)]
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
        SessionsCmd::Revoke { id, yes } => {
            confirm(g, yes, &format!("End session {id}?"))?;
            let v = api.post(&format!("/api/v1/terminal-sessions/{}/revoke", enc(&id)), &json!({})).await?;
            out::result(g.output, &v, None);
            Ok(())
        }
    }
}
