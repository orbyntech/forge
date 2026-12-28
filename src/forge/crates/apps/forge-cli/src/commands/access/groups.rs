//! `forge access groups|effective`.

use clap::Subcommand;
use forge_api_types::access::NewGroup;
use reqwest::Method;
use serde_json::Value;

use super::{group_id, scope, show, user_key};
use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::support::lookup::enc;
use crate::support::{DeletePrompt, confirm_delete};

#[derive(Subcommand, Debug)]
pub enum GroupsCmd {
    /// Every group with its member ids.
    List,
    /// Create an empty group (`access.manage`).
    Create {
        name: String,
        #[arg(long, default_value = "")]
        description: String,
    },
    /// Delete a group: its members lose every grant through it at once.
    Delete {
        /// Group id or name.
        group: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Add a user (needs MFA and every action the group holds at its scopes).
    AddMember {
        /// Group id or name.
        group: String,
        /// Username, email or id.
        user: String,
    },
    /// Remove a user; their grants through the group end at once. Asks you
    /// to type the user as given (D-287).
    RemoveMember {
        /// Group id or name.
        group: String,
        /// Username, email or id.
        user: String,
        /// Accepted for old scripts; removing a member still asks (D-287).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

pub async fn groups(g: &Global, api: &mut Api, cmd: GroupsCmd) -> Result<()> {
    match cmd {
        GroupsCmd::List => {
            let v = api.get("/api/v1/access/groups").await?;
            show(
                g,
                &v,
                Some(&[("ID", "/id"), ("NAME", "/name"), ("MEMBERS", "/members"), ("DESCRIPTION", "/description")]),
            )
        }
        GroupsCmd::Create { name, description } => {
            let v = api.post("/api/v1/access/groups", &group_body(name, description)?).await?;
            show(g, &v, None)
        }
        GroupsCmd::Delete { group, yes } => {
            let id = group_id(api, &group).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Delete group {group}? Its members lose every grant through it at once."),
                    expected: &group,
                    yes,
                },
            )?;
            let v = api.call(Method::DELETE, &format!("/api/v1/access/groups/{}", enc(&id)), None).await?;
            show(g, &v, None)
        }
        GroupsCmd::AddMember { group, user } => {
            let id = group_id(api, &group).await?;
            let uid = crate::commands::users::user_id(api, &user).await?;
            let url = format!("/api/v1/access/groups/{}/members/{}", enc(&id), enc(&uid));
            let v = api.call(Method::PUT, &url, None).await?;
            show(g, &v, None)
        }
        GroupsCmd::RemoveMember { group, user, yes } => {
            let id = group_id(api, &group).await?;
            let uid = crate::commands::users::user_id(api, &user).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Remove {user} from group {group}? Their grants through it end at once."),
                    expected: &user,
                    yes,
                },
            )?;
            let url = format!("/api/v1/access/groups/{}/members/{}", enc(&id), enc(&uid));
            let v = api.call(Method::DELETE, &url, None).await?;
            show(g, &v, None)
        }
    }
}

/// The body of `POST /api/v1/access/groups`.
pub(super) fn group_body(name: String, description: String) -> Result<Value> {
    Ok(serde_json::to_value(NewGroup { name, description })?)
}

/// The `GET /api/v1/access/effective` path for `user` (an id, a username or
/// an email) at `scope`.
pub(super) fn effective_path(user: &str, scope: &str) -> String {
    format!("/api/v1/access/effective?{}={}&scope={}", user_key(user), enc(user), enc(scope))
}

/// `2027-01-31T01:00:00Z` or epoch milliseconds, as epoch milliseconds.
pub(super) fn moment(s: &str) -> Result<i64> {
    let format = &time::format_description::well_known::Rfc3339;

    s.parse::<i64>()
        .ok()
        .or_else(|| {
            let t = time::OffsetDateTime::parse(s, format).ok()?;

            i64::try_from(t.unix_timestamp_nanos() / 1_000_000).ok()
        })
        .ok_or_else(|| {
            CliError::usage(format!("--at: `{s}` is not a time such as 2027-01-31T01:00:00Z or epoch milliseconds"))
        })
}

/// Which access to show.
pub struct EffectiveArgs {
    pub user: String,
    pub scope: String,
    pub allowed: bool,
    pub at: Option<String>,
}

pub async fn effective(g: &Global, api: &mut Api, a: EffectiveArgs) -> Result<()> {
    let s = scope(api, a.scope).await?;
    let at = a.at.as_deref().map(moment).transpose()?.map_or_else(String::new, |t| format!("&at={t}"));
    let mut v = api.get(&format!("{}{at}", effective_path(&a.user, &s))).await?;

    if a.allowed
        && let Some(list) = v["actions"].as_array_mut()
    {
        list.retain(|a| a["allowed"] == true);
    }

    show(g, &v, None)
}
