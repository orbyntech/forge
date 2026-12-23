//! `forge api-keys`.

use clap::Subcommand;
use reqwest::Method;

use crate::error::Result;
use crate::out::{self};
use crate::support::{DeletePrompt, confirm_delete};
use crate::{Global, connect, target};

use crate::support::lookup::*;
use crate::support::tokens::*;

#[derive(Subcommand, Debug)]
pub enum ApiKeysCmd {
    /// Your personal API keys, or another user's (platform admins).
    List {
        /// Another user's keys (user id; needs Platform admin).
        #[arg(long)]
        user: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Create a key; the secret is printed once.
    Create {
        name: String,
        /// Days until it expires (1-3650; default 90).
        #[arg(long, conflicts_with = "never_expires")]
        expires_days: Option<u32>,
        /// A key that never expires (flagged in lists).
        #[arg(long)]
        never_expires: bool,
        /// May run MFA-guarded actions without a prompt (CI). Needs an
        /// MFA-verified session and `[security] allow_elevated_tokens`.
        #[arg(long)]
        elevated: bool,
        /// Restrict the key to these actions at a scope:
        /// `<kind>:<id>=<action>[,<action>…]`, for example
        /// `environment:<id>=view,health.view`. Repeat for more scopes. Without
        /// it the key acts with all of your access; with it, only with what
        /// is listed and never more than you hold.
        #[arg(long = "allow", value_name = "SCOPE=ACTIONS")]
        allow: Vec<String>,
    },
    /// Delete a key (id).
    Delete {
        id: String,
        /// Another user's key (user id; needs Platform admin).
        #[arg(long)]
        user: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Revoke every API key of a user (platform admins).
    RevokeAll {
        /// The user id.
        #[arg(long)]
        user: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn api_keys(g: &Global, cmd: ApiKeysCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ApiKeysCmd::List { user, paging } => {
            let path =
                user.map_or_else(|| "/api/v1/api-keys".to_owned(), |u| format!("/api/v1/users/{}/api-keys", enc(&u)));
            let v = api.get(&path).await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("PREFIX", "/prefix"),
                    ("ELEVATED", "/elevated"),
                    ("RESTRICTED", "/restrictions"),
                    ("EXPIRES", "/expires_at"),
                    ("USED", "/last_used_at"),
                ]),
                paging,
            );
            Ok(())
        }
        ApiKeysCmd::Create { name, expires_days, never_expires, elevated, allow } => {
            let flags = TokenFlags { never_expires, elevated };
            let restrictions = restrictions(&mut api, &allow).await?;
            let body = token_body(name, expires_days, flags, restrictions)?;
            let v = api.post("/api/v1/api-keys", &body).await?;
            crate::history::capture::sensitive();

            if g.output == out::Format::Table {
                crate::errln!("Store this secret now; Forge shows it only once.");
            }

            show(g, &v, None)
        }
        ApiKeysCmd::Delete { id, user, yes } => {
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Delete API key {id}? Scripts using it stop working."),
                    expected: &id,
                    yes,
                },
            )?;

            let path = match user {
                Some(u) => format!("/api/v1/users/{}/api-keys/{}", enc(&u), enc(&id)),
                None => format!("/api/v1/api-keys/{}", enc(&id)),
            };

            let v = api.call(Method::DELETE, &path, None).await?;
            show(g, &v, None)
        }
        ApiKeysCmd::RevokeAll { user, yes } => {
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Revoke every API key of user {user}? Their scripts stop working."),
                    expected: &user,
                    yes,
                },
            )?;
            let v = api.call(Method::DELETE, &format!("/api/v1/users/{}/api-keys", enc(&user)), None).await?;
            show(g, &v, None)
        }
    }
}
