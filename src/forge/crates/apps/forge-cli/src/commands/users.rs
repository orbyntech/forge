//! `forge users`.

use clap::Subcommand;
use forge_api_types::tenancy::{CreateUser, UpdateUser};
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::out::{self};
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum UsersCmd {
    /// People with a Forge account (needs user.manage).
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Create a local account. The password is read from stdin.
    Create {
        username: String,
        #[arg(long)]
        email: Option<String>,
        #[arg(long, default_value = "")]
        display_name: String,
        /// Read the initial password from stdin (required).
        #[arg(long, required = true)]
        password_stdin: bool,
    },
    /// Disable an account: its sessions and API keys stop working at once.
    Disable {
        /// The user (id, username or email).
        user: String,
        /// Do not ask first (required with --non-interactive).
        #[arg(long)]
        yes: bool,
    },
    /// Enable a disabled account again. Its old API keys stay deleted.
    Enable {
        /// The user (id, username or email).
        user: String,
    },
    /// Delete an account. Needs MFA; never yourself or the last platform admin.
    Delete {
        /// The user (id, username or email).
        user: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Remove all passkeys of a user (lost device). Needs MFA, and the
    /// user's name typed at the terminal.
    ResetPasskeys {
        user: String,
        /// Accepted and ignored: removing passkeys always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub(crate) async fn user_id(api: &mut Api, u: &str) -> Result<String> {
    Ok(id_of(&resolve(api, "/api/v1/users", "", &["username", "email"], "user", u).await?))
}

pub async fn users(g: &Global, cmd: UsersCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        UsersCmd::List { paging } => {
            let v = api.get("/api/v1/users").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("USERNAME", "/username"),
                    ("EMAIL", "/email"),
                    ("NAME", "/display_name"),
                    ("DISABLED", "/disabled"),
                    ("LAST ACTIVE", "/last_active"),
                ]),
                paging,
            );
            Ok(())
        }
        UsersCmd::Create { username, email, display_name, password_stdin: _ } => {
            let password = secret_from_stdin("password")?;
            let v = api.post("/api/v1/users", &user_body(username, email, display_name, password)?).await?;
            show(g, &v, None)
        }
        UsersCmd::Disable { user, yes } => {
            let id = user_id(&mut api, &user).await?;
            confirm(g, yes, &format!("Disable {user}? Their sessions and API keys stop working at once."))?;
            let v =
                api.call(Method::PATCH, &format!("/api/v1/users/{}", enc(&id)), Some(&disabled_body(true)?)).await?;
            show(g, &v, None)
        }
        UsersCmd::Enable { user } => {
            let id = user_id(&mut api, &user).await?;
            let v =
                api.call(Method::PATCH, &format!("/api/v1/users/{}", enc(&id)), Some(&disabled_body(false)?)).await?;
            show(g, &v, None)
        }
        UsersCmd::Delete { user, yes } => {
            let id = user_id(&mut api, &user).await?;
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Delete the account {user} on {}?", t.server), expected: &user, yes },
            )?;
            api.call(Method::DELETE, &format!("/api/v1/users/{}", enc(&id)), None).await?;
            show(g, &serde_json::to_value(Deleted { deleted: &id, user: &user })?, None)
        }
        UsersCmd::ResetPasskeys { user, yes } => {
            let id = user_id(&mut api, &user).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove every passkey of {user} on {}?", t.server),
                    expected: &user,
                    yes,
                },
            )?;
            let v = api.call(Method::DELETE, &format!("/api/v1/users/{id}/passkeys"), None).await?;
            show(g, &v, None)
        }
    }
}

/// What `forge users delete` prints.
#[derive(Serialize)]
struct Deleted<'a> {
    deleted: &'a str,
    user: &'a str,
}

/// The body of `PATCH /api/v1/users/{id}` that disables or enables an account.
pub(super) fn disabled_body(disabled: bool) -> Result<Value> {
    Ok(serde_json::to_value(UpdateUser { disabled: Some(disabled), display_name: None })?)
}

/// The body of `POST /api/v1/users`.
pub(super) fn user_body(
    username: String,
    email: Option<String>,
    display_name: String,
    password: String,
) -> Result<Value> {
    Ok(serde_json::to_value(CreateUser { username: Some(username), email, display_name, password })?)
}

#[cfg(test)]
mod tests;
