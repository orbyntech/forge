//! `forge users` and `forge access`.

use clap::Subcommand;
use forge_api_types::tenancy::CreateUser;
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::Result;
use crate::out::{self};
use crate::support::confirm;
use crate::{Global, connect, target};

use super::*;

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

#[derive(Subcommand, Debug)]
pub enum AccessCmd {
    /// Role bindings: yours, plus those on scopes where you hold user.manage.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Give a user a role on a scope.
    Grant {
        /// Username, email or id.
        user: String,
        /// platform_admin, workspace_admin, operator, developer, dba, auditor or customer.
        role: String,
        /// `platform:root`, `workspace:<id>`, `tenant:<id>`, `cluster:<id|name>` or `environment:<id>`.
        scope: String,
        #[arg(long)]
        yes: bool,
    },
    /// Remove a role binding by id.
    Revoke {
        binding: String,
        #[arg(long)]
        yes: bool,
    },
    /// Every action an access profile can hold, whether it needs MFA and which roles hold it.
    Catalog,
    /// Access profiles: named, versioned sets of actions (D-086).
    #[command(subcommand)]
    Profiles(crate::commands::access::ProfilesCmd),
    /// Profiles given to users, service accounts or groups at a scope.
    #[command(subcommand)]
    Assignments(crate::commands::access::AssignmentsCmd),
    /// User groups: assign a profile to a group to grant it to every member.
    #[command(subcommand)]
    Groups(crate::commands::access::GroupsCmd),
    /// Every action a user may perform at a scope, and the assignments behind it.
    Effective {
        /// Username, email or id.
        user: String,
        /// `workspace:<id>`, `cluster:<id|name>`, `project:<id>`, `environment:<id>`, `server:<id>` or `service:<id>`.
        scope: String,
        /// List only the allowed actions.
        #[arg(long)]
        allowed: bool,
    },
}

pub async fn access(g: &Global, cmd: AccessCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        AccessCmd::List { paging } => {
            let v = api.get("/api/v1/role-bindings").await?;
            out::list_value(
                g.output,
                v,
                "",
                Some(&[
                    ("ID", "/id"),
                    ("USER", "/user_id"),
                    ("ROLE", "/role"),
                    ("KIND", "/scope/kind"),
                    ("SCOPE", "/scope/id"),
                ]),
                paging,
            );
            Ok(())
        }
        AccessCmd::Grant { user, role, scope, yes } => {
            let uid = user_id(&mut api, &user).await?;

            let scope = match scope.split_once(':') {
                Some(("cluster", c)) => format!("cluster:{}", cluster_id(&mut api, c).await?),
                _ => scope,
            };

            confirm(g, yes, &format!("Give {user} the role {role} on {scope} at {}?", t.server))?;
            let v = api.post("/api/v1/role-bindings", &json!({ "user_id": uid, "role": role, "scope": scope })).await?;
            show(g, &v, None)
        }
        AccessCmd::Revoke { binding, yes } => {
            confirm(g, yes, &format!("Remove role binding {binding}?"))?;
            let v = api.call(Method::DELETE, &format!("/api/v1/role-bindings/{}", enc(&binding)), None).await?;
            show(g, &v, None)
        }
        AccessCmd::Catalog => crate::commands::access::catalog(g, &mut api).await,
        AccessCmd::Profiles(c) => crate::commands::access::profiles(g, &mut api, c).await,
        AccessCmd::Assignments(c) => crate::commands::access::assignments(g, &mut api, c).await,
        AccessCmd::Groups(c) => crate::commands::access::groups(g, &mut api, c).await,
        AccessCmd::Effective { user, scope, allowed } => {
            crate::commands::access::effective(g, &mut api, &user, scope, allowed).await
        }
    }
}
