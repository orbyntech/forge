//! `forge connectors`: AI apps connected through MCP.

use clap::Subcommand;
use serde_json::json;

use crate::error::Result;
use crate::out::{self};
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum ConnectorsCmd {
    /// AI apps connected through MCP: yours, or everyone's with --all (user.manage).
    List {
        /// Everyone's connections (needs user.manage).
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        paging: out::PageArgs,
    },
    /// Disconnect one app connection; its tokens stop working.
    Revoke {
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Registered OAuth clients (dynamic client registration).
    Clients,
    /// Revoke a registered client and every connection made with it.
    RevokeClient {
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn connectors(g: &Global, cmd: ConnectorsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ConnectorsCmd::List { all, paging } => {
            let v = api.get(if all { "/api/v1/connected-apps?all=true" } else { "/api/v1/connected-apps" }).await?;
            out::list_value(
                g.output,
                v,
                "/connections",
                Some(&[
                    ("ID", "/id"),
                    ("APP", "/client_name"),
                    ("MODE", "/mode"),
                    ("REDIRECT", "/redirect_host"),
                    ("USED", "/last_used_at"),
                    ("REVOKED", "/revoked_at"),
                ]),
                paging,
            );
            Ok(())
        }
        ConnectorsCmd::Revoke { id, yes } => {
            confirm_delete(g, &DeletePrompt { what: &format!("Disconnect app connection {id}?"), expected: &id, yes })?;
            let v = api.post(&format!("/api/v1/connected-apps/{}/revoke", enc(&id)), &json!({})).await?;
            show(g, &v, None)
        }
        ConnectorsCmd::Clients => {
            let v = api.get("/api/v1/oauth/clients").await?;
            show(
                g,
                &rows(&v, "/clients"),
                Some(&[
                    ("CLIENT", "/client_id"),
                    ("NAME", "/name"),
                    ("USED", "/last_used_at"),
                    ("REVOKED", "/revoked_at"),
                ]),
            )
        }
        ConnectorsCmd::RevokeClient { id, yes } => {
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Revoke OAuth client {id} and all its connections?"),
                    expected: &id,
                    yes,
                },
            )?;
            let v = api.post(&format!("/api/v1/oauth/clients/{}/revoke", enc(&id)), &json!({})).await?;
            show(g, &v, None)
        }
    }
}
