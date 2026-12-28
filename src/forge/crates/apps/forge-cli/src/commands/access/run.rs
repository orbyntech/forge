//! `forge access`: role bindings.

use clap::Subcommand;
use reqwest::Method;
use serde::Serialize;
use serde_json::Value;

use crate::error::Result;
use crate::out::{self};
use crate::support::lookup::looks_like_id;
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

use crate::support::lookup::*;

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
        /// platform_admin, workspace_admin, operator, developer, dba, auditor or viewer
        /// (`customer`, its stored id, works too).
        role: String,
        /// `platform:root`, `workspace:<id>`, `tenant:<id>`, `cluster:<id|name>` or `environment:<id>`.
        scope: String,
        #[arg(long)]
        yes: bool,
    },
    /// Remove a role binding by id.
    Revoke {
        binding: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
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
        /// The access at this time, with the windows that are open then:
        /// `2027-01-31T01:00:00Z` or epoch milliseconds. Default: now.
        #[arg(long)]
        at: Option<String>,
    },
}

/// The stored id of a role name: `viewer` becomes `customer`, so servers
/// that predate the alias accept it too. Anything else is sent as typed and
/// the server rejects an unknown role.
pub(crate) fn role_id(name: &str) -> String {
    let name = name.trim();

    name.parse::<forge_core::Role>().map_or_else(|_| name.to_owned(), |r| r.as_str().to_owned())
}

/// The body of `POST /api/v1/role-bindings`: the user by id or by login.
#[derive(Debug, Serialize)]
struct NewBinding<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    login: Option<&'a str>,
    role: &'a str,
    scope: &'a str,
}

/// The body that gives `user` (an id, a username or an email) `role` on
/// `scope`. The server looks a login up, so a workspace admin, who may not
/// list every account, can grant by name.
pub(crate) fn grant_body(user: &str, role: &str, scope: &str) -> Result<Value> {
    let by_id = looks_like_id(user);
    let body = NewBinding { user_id: by_id.then_some(user), login: (!by_id).then_some(user), role, scope };

    Ok(serde_json::to_value(body)?)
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
            let role = role_id(&role);

            let scope = match scope.split_once(':') {
                Some(("cluster", c)) => format!("cluster:{}", cluster_id(&mut api, c).await?),
                _ => scope,
            };

            confirm(g, yes, &format!("Give {user} the role {role} on {scope} at {}?", t.server))?;
            let v = api.post("/api/v1/role-bindings", &grant_body(&user, &role, &scope)?).await?;
            show(g, &v, None)
        }
        AccessCmd::Revoke { binding, yes } => {
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove role binding {binding}?"), expected: &binding, yes },
            )?;
            let v = api.call(Method::DELETE, &format!("/api/v1/role-bindings/{}", enc(&binding)), None).await?;
            show(g, &v, None)
        }
        AccessCmd::Catalog => crate::commands::access::catalog(g, &mut api).await,
        AccessCmd::Profiles(c) => crate::commands::access::profiles(g, &mut api, c).await,
        AccessCmd::Assignments(c) => crate::commands::access::assignments(g, &mut api, c).await,
        AccessCmd::Groups(c) => crate::commands::access::groups(g, &mut api, c).await,
        AccessCmd::Effective { user, scope, allowed, at } => {
            crate::commands::access::effective(g, &mut api, super::EffectiveArgs { user, scope, allowed, at }).await
        }
    }
}
