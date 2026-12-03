//! `forge api-keys` and `forge connectors`.

use clap::Subcommand;
use reqwest::Method;
use serde_json::json;

use crate::cmds::confirm;
use crate::error::Result;
use crate::out::{self};
use crate::{Global, connect, target};

use super::*;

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
        #[arg(long)]
        yes: bool,
    },
    /// Revoke every API key of a user (platform admins).
    RevokeAll {
        /// The user id.
        #[arg(long)]
        user: String,
        #[arg(long)]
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
            let mut body = json!({ "name": name, "expires_days": expires_days, "never_expires": never_expires });

            if elevated {
                body["elevated"] = json!(true);
            }

            if let Some(r) = restrictions(&mut api, &allow).await? {
                body["restrictions"] = r;
            }

            let v = api.post("/api/v1/api-keys", &body).await?;
            crate::history::capture::sensitive();

            if g.output == out::Format::Table {
                crate::errln!("Store this secret now; Forge shows it only once.");
            }

            show(g, &v, None)
        }
        ApiKeysCmd::Delete { id, user, yes } => {
            confirm(g, yes, &format!("Delete API key {id}? Scripts using it stop working."))?;

            let path = match user {
                Some(u) => format!("/api/v1/users/{}/api-keys/{}", enc(&u), enc(&id)),
                None => format!("/api/v1/api-keys/{}", enc(&id)),
            };

            let v = api.call(Method::DELETE, &path, None).await?;
            show(g, &v, None)
        }
        ApiKeysCmd::RevokeAll { user, yes } => {
            confirm(g, yes, &format!("Revoke every API key of user {user}? Their scripts stop working."))?;
            let v = api.call(Method::DELETE, &format!("/api/v1/users/{}/api-keys", enc(&user)), None).await?;
            show(g, &v, None)
        }
    }
}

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
        #[arg(long)]
        yes: bool,
    },
    /// Registered OAuth clients (dynamic client registration).
    Clients,
    /// Revoke a registered client and every connection made with it.
    RevokeClient {
        id: String,
        #[arg(long)]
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
            confirm(g, yes, &format!("Disconnect app connection {id}?"))?;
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
            confirm(g, yes, &format!("Revoke OAuth client {id} and all its connections?"))?;
            let v = api.post(&format!("/api/v1/oauth/clients/{}/revoke", enc(&id)), &json!({})).await?;
            show(g, &v, None)
        }
    }
}
