//! `forge nodes enroll-token list|revoke`: unused enrollment tokens.

use clap::Subcommand;
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

use crate::api::Api;
use crate::error::{CliError, Result};
use crate::out::{self, Col};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

const TOKENS_PATH: &str = "/api/v1/enrollment-tokens";

/// `forge nodes enroll-token list`.
pub(crate) const TOKEN_COLS: &[Col] = &[
    ("ID", "/id"),
    ("HOSTNAME", "/hostname"),
    ("CLUSTER", "/cluster"),
    ("EXPIRES", "/expires_at"),
    ("CREATED BY", "/created_by"),
];

/// What `revoke` prints.
#[derive(Serialize)]
struct Revoked {
    revoked: String,
}

#[derive(Subcommand, Debug)]
pub enum EnrollTokenCmd {
    /// Unused enrollment tokens that have not expired.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Revoke an unused enrollment token, so it can no longer enroll a node.
    Revoke {
        /// The token's id, or a prefix of it that matches one unused token.
        // Not named `token`: that id is the global `--token` (FORGE_TOKEN),
        // which a positional of the same name would replace.
        id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn enroll_tokens(g: &Global, cmd: EnrollTokenCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        EnrollTokenCmd::List { paging } => {
            let mut rows = crate::support::rows_of(api.get(TOKENS_PATH).await?);
            crate::support::lookup::add_cluster_names(&mut api, &mut rows).await;
            crate::support::lookup::add_creator_names(&mut api, &mut rows).await;
            out::list(g.output, rows, Some(TOKEN_COLS), paging.into(), out::Total::Rows);
            Ok(())
        }
        EnrollTokenCmd::Revoke { id: needle, yes } => {
            let id = token_id(&mut api, &needle).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Revoke enrollment token {id} on {}?", t.server),
                    expected: &needle,
                    yes,
                },
            )?;
            api.call(Method::DELETE, &format!("{TOKENS_PATH}/{}", enc(&id)), None).await?;
            out::result(g.output, &serde_json::to_value(Revoked { revoked: id })?, None);
            Ok(())
        }
    }
}

/// The id of the unused token `needle` names: its id, or a prefix that
/// matches exactly one. A needle that matches none is sent as given, so the
/// server says whether the token is unknown, used or expired.
async fn token_id(api: &mut Api, needle: &str) -> Result<String> {
    let list = api.get(TOKENS_PATH).await?;

    pick_token(&list, needle)
}

/// [`token_id`] over a fetched list.
pub(crate) fn pick_token(list: &Value, needle: &str) -> Result<String> {
    let ids: Vec<&str> = list.as_array().into_iter().flatten().filter_map(|t| t["id"].as_str()).collect();

    if ids.contains(&needle) {
        return Ok(needle.to_owned());
    }

    let matches: Vec<&str> = ids.into_iter().filter(|id| id.starts_with(needle)).collect();

    match matches.as_slice() {
        [] => Ok(needle.to_owned()),
        [one] => Ok((*one).to_owned()),
        many => Err(CliError::usage(format!(
            "`{needle}` matches {} unused tokens; give more of the id: {}",
            many.len(),
            many.join(", ")
        ))
        .with_code("ambiguous")),
    }
}
