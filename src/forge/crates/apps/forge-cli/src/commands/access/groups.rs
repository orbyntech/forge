//! `forge access groups|effective`.

use clap::Subcommand;
use forge_api_types::access::NewGroup;
use reqwest::Method;
use serde_json::Value;

use super::{group_id, scope, show};
use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::support::confirm;
use crate::support::lookup::enc;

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
        #[arg(long)]
        yes: bool,
    },
    /// Add a user (needs MFA and every action the group holds at its scopes).
    AddMember {
        /// Group id or name.
        group: String,
        /// Username, email or id.
        user: String,
    },
    /// Remove a user; their grants through the group end at once.
    RemoveMember {
        /// Group id or name.
        group: String,
        /// Username, email or id.
        user: String,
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
            confirm(g, yes, &format!("Delete group {group}? Its members lose every grant through it at once."))?;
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
        GroupsCmd::RemoveMember { group, user } => {
            let id = group_id(api, &group).await?;
            let uid = crate::commands::users::user_id(api, &user).await?;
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

pub async fn effective(g: &Global, api: &mut Api, user: &str, s: String, allowed: bool) -> Result<()> {
    let uid = crate::commands::users::user_id(api, user).await?;
    let s = scope(api, s).await?;
    let mut v = api.get(&format!("/api/v1/access/effective?user_id={}&scope={}", enc(&uid), enc(&s))).await?;
    if allowed && let Some(list) = v["actions"].as_array_mut() {
        list.retain(|a| a["allowed"] == true);
    }

    show(g, &v, None)
}
