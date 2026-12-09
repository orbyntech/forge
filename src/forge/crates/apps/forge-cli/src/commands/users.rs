//! `forge users`.

use clap::Subcommand;
use forge_api_types::tenancy::CreateUser;
use reqwest::Method;
use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::out::{self};
use crate::support::confirm;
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
    /// Remove all passkeys of a user (lost device). Needs MFA.
    ResetPasskeys {
        user: String,
        #[arg(long)]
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
        UsersCmd::ResetPasskeys { user, yes } => {
            let id = user_id(&mut api, &user).await?;
            confirm(g, yes, &format!("Remove every passkey of {user}?"))?;
            let v = api.call(Method::DELETE, &format!("/api/v1/users/{id}/passkeys"), None).await?;
            show(g, &v, None)
        }
    }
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
