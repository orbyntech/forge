//! `forge auth sessions`: your own browser and app sign-ins on the server.
//!
//! Session ids are not session tokens: revoking one by id signs that
//! browser or app out.

use clap::Subcommand;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

const BASE: &str = "/api/v1/me/sessions";

const COLS: &[Col] = &[
    ("ID", "/id"),
    ("KIND", "/kind"),
    ("CURRENT", "/current"),
    ("IP", "/ip"),
    ("LAST SEEN", "/last_seen"),
    ("CREATED", "/created_at"),
    ("EXPIRES", "/expires_at"),
    ("USER AGENT", "/user_agent"),
];

#[derive(Subcommand, Debug)]
pub enum AuthSessionsCmd {
    /// Your sessions: browsers and apps signed in as you, newest first.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Sign one session out (a browser or app; this CLI's own session too).
    Revoke {
        /// The session id from `forge auth sessions list` (or a unique prefix).
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// What `revoke` reads of the picked session.
#[derive(Deserialize)]
struct Picked {
    id: String,
    #[serde(default)]
    current: bool,
}

/// The answer `forge auth sessions revoke` prints.
#[derive(Serialize)]
struct Revoked<'a> {
    revoked: &'a str,
}

/// The session whose id is `needle` or starts with it (one match only).
pub(crate) fn pick_session(all: &Value, needle: &str) -> Result<Value> {
    let hits: Vec<&Value> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["id"].as_str().is_some_and(|id| id == needle || id.starts_with(needle)))
        .collect();

    match hits.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(CliError::new(Exit::NotFound, format!("no session `{needle}` of yours"))),
        _ => Err(CliError::usage(format!("`{needle}` matches {} sessions; give more of the id", hits.len()))
            .with_code("ambiguous")),
    }
}

pub async fn run(g: &Global, cmd: AuthSessionsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        AuthSessionsCmd::List { paging } => {
            let v = api.get(BASE).await?;
            out::list_value(g.output, v, "", Some(COLS), paging);
            Ok(())
        }
        AuthSessionsCmd::Revoke { id, yes } => {
            let s = Picked::deserialize(pick_session(&api.get(BASE).await?, &id)?)?;
            let what = if s.current { "this session (you will be signed out)" } else { "the session" };
            confirm_delete(g, &DeletePrompt { what: &format!("Sign out {what} {}?", s.id), expected: &id, yes })?;
            api.call(Method::DELETE, &format!("{BASE}/{}", enc(&s.id)), None).await?;
            out::result(g.output, &serde_json::to_value(Revoked { revoked: &s.id })?, None);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
