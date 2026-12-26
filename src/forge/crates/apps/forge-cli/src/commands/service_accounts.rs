//! `forge service-accounts`.

use clap::Subcommand;
use forge_api_types::service_account::{Change, NewServiceAccount};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out;
use crate::support::lookup::{enc, looks_like_id};
use crate::support::tokens::{TokenFlags, token_body};
use crate::support::{DeletePrompt, confirm, confirm_delete, show};

#[derive(Subcommand, Debug)]
pub enum ServiceAccountsCmd {
    /// Service accounts, with owner, token count and last use.
    List,
    /// Create a service account (`svc-<name>`); give it access with `forge access assignments add`.
    Create {
        /// 3–40 of a-z, 0-9 and -.
        name: String,
        #[arg(long, default_value = "")]
        description: String,
        /// The accountable person (username or email); default you.
        #[arg(long)]
        owner: Option<String>,
    },
    /// Stop the account: its tokens fail at once and open sessions end.
    Disable {
        /// Service account id or `svc-<name>`.
        account: String,
        #[arg(long)]
        yes: bool,
    },
    /// Allow a disabled account again.
    Enable {
        /// Service account id or `svc-<name>`.
        account: String,
    },
    /// Delete the account with its tokens, sessions and access; its audit
    /// history stays. Needs MFA.
    Delete {
        /// Service account id or `svc-<name>`.
        account: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// The account's tokens (no secrets).
    Tokens {
        /// Service account id or `svc-<name>`.
        account: String,
    },
    /// Issue a token; the secret is printed once.
    TokenCreate {
        /// Service account id or `svc-<name>`.
        account: String,
        /// A label for the token, 1–80 characters.
        name: String,
        /// Days until it expires (1–3650; default 90).
        #[arg(long, conflicts_with = "never_expires")]
        expires_days: Option<u32>,
        /// A token that never expires (flagged in lists).
        #[arg(long)]
        never_expires: bool,
        /// May run MFA-guarded actions without a prompt (CI). Needs an
        /// MFA-verified session and `[security] allow_elevated_tokens`.
        #[arg(long)]
        elevated: bool,
        /// Restrict the token to these actions at a scope:
        /// `<kind>:<id>=<action>[,<action>…]`, for example
        /// `service:<id>=view,deploy`. Repeat for more scopes. Without it
        /// the token acts with all of the account's access; with it, only
        /// with what is listed and never more than the account holds.
        #[arg(long = "allow", value_name = "SCOPE=ACTIONS")]
        allow: Vec<String>,
    },
    /// Revoke a token (no MFA needed).
    TokenRevoke {
        /// Service account id or `svc-<name>`.
        account: String,
        /// Token id from `forge service-accounts tokens`.
        // Not named `token`: that id is the global `--token` (FORGE_TOKEN),
        // which a positional of the same name would replace.
        token_id: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// The body of `POST /api/v1/service-accounts`.
pub(super) fn account_body(name: String, description: String, owner: Option<String>) -> Result<Value> {
    Ok(serde_json::to_value(NewServiceAccount { name, description, owner })?)
}

/// The body of `PATCH /api/v1/service-accounts/{id}`.
pub(super) fn change_body(disabled: bool) -> Result<Value> {
    Ok(serde_json::to_value(Change { disabled: Some(disabled) })?)
}

/// The id of a service account named by id, `svc-<name>` or `<name>`.
pub(crate) async fn account_id(api: &mut Api, a: &str) -> Result<String> {
    Ok(account(api, a).await?.id)
}

/// A service account as the list names it.
#[derive(Deserialize)]
struct Account {
    id: String,
    name: String,
}

/// The service account named by id, `svc-<name>` or `<name>`.
async fn account(api: &mut Api, a: &str) -> Result<Account> {
    let list = api.get("/api/v1/service-accounts").await?;
    let want = if a.starts_with("svc-") || looks_like_id(a) { a.to_owned() } else { format!("svc-{a}") };
    let found = list.as_array().into_iter().flatten().find(|x| x["id"] == want.as_str() || x["name"] == want.as_str());
    match found {
        Some(x) => Ok(Account::deserialize(x)?),
        None => Err(crate::error::CliError::new(crate::error::Exit::NotFound, format!("no service account `{a}`"))),
    }
}

/// What `forge service-accounts delete` prints.
#[derive(Serialize)]
struct Deleted<'a> {
    deleted: &'a str,
    name: &'a str,
}

pub async fn service_accounts(g: &Global, cmd: ServiceAccountsCmd) -> Result<()> {
    let t = crate::target(g)?;
    let mut api = crate::connect(g, &t).await?;
    let api = &mut api;

    match cmd {
        ServiceAccountsCmd::List => {
            let v = api.get("/api/v1/service-accounts").await?;
            show(
                g,
                &v,
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("OWNER", "/owner"),
                    ("DISABLED", "/disabled"),
                    ("TOKENS", "/tokens"),
                    ("USED", "/last_used_at"),
                ]),
            )
        }
        ServiceAccountsCmd::Create { name, description, owner } => {
            let v = api.post("/api/v1/service-accounts", &account_body(name, description, owner)?).await?;
            show(g, &v, None)
        }
        ServiceAccountsCmd::Disable { account, yes } => {
            let id = account_id(api, &account).await?;
            confirm(g, yes, &format!("Disable {account}? Its tokens stop working at once."))?;
            let v = api
                .call(Method::PATCH, &format!("/api/v1/service-accounts/{}", enc(&id)), Some(&change_body(true)?))
                .await?;
            show(g, &v, None)
        }
        ServiceAccountsCmd::Enable { account } => {
            let id = account_id(api, &account).await?;
            let v = api
                .call(Method::PATCH, &format!("/api/v1/service-accounts/{}", enc(&id)), Some(&change_body(false)?))
                .await?;
            show(g, &v, None)
        }
        ServiceAccountsCmd::Delete { account: named, yes } => {
            let Account { id, name } = account(api, &named).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Delete {name} on {}? Its tokens stop working and its access is removed.", t.server),
                    expected: &name,
                    yes,
                },
            )?;
            api.call(Method::DELETE, &format!("/api/v1/service-accounts/{}", enc(&id)), None).await?;
            show(g, &serde_json::to_value(Deleted { deleted: &id, name: &name })?, None)
        }
        ServiceAccountsCmd::Tokens { account } => {
            let id = account_id(api, &account).await?;
            let v = api.get(&format!("/api/v1/service-accounts/{}/tokens", enc(&id))).await?;
            show(
                g,
                &v,
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("PREFIX", "/prefix"),
                    ("ELEVATED", "/elevated"),
                    ("EXPIRES", "/expires_at"),
                    ("USED", "/last_used_at"),
                ]),
            )
        }
        ServiceAccountsCmd::TokenCreate { account, name, expires_days, never_expires, elevated, allow } => {
            let id = account_id(api, &account).await?;
            let flags = TokenFlags { never_expires, elevated };
            let restrictions = crate::support::tokens::restrictions(api, &allow).await?;
            let body = token_body(name, expires_days, flags, restrictions)?;
            let v = api.post(&format!("/api/v1/service-accounts/{}/tokens", enc(&id)), &body).await?;
            crate::history::capture::sensitive();

            if g.output == out::Format::Table {
                crate::errln!("Store this secret now; Forge shows it only once.");
            }

            show(g, &v, None)
        }
        ServiceAccountsCmd::TokenRevoke { account, token_id: token, yes } => {
            let id = account_id(api, &account).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Revoke token {token} of {account}? Anything using it stops working."),
                    expected: &token,
                    yes,
                },
            )?;
            let v = api
                .call(Method::DELETE, &format!("/api/v1/service-accounts/{}/tokens/{}", enc(&id), enc(&token)), None)
                .await?;
            show(g, &v, None)
        }
    }
}

#[cfg(test)]
mod tests;
