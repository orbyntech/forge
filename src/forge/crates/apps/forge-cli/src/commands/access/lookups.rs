//! Shared helpers: printing a result, naming users and resolving profile
//! names and scopes.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::{cluster_id, looks_like_id, node_id, node_names};

pub(super) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

/// The field a request names `user` in: `user_id` for an id, else `login`
/// (a username or an email), which the server looks up. Looking the name up
/// in `GET /users` instead would need `user.manage` on the platform, which a
/// workspace admin does not hold.
pub(super) fn user_key(user: &str) -> &'static str {
    if looks_like_id(user) { "user_id" } else { "login" }
}

/// A profile id, or a profile name looked up in the list.
pub(super) async fn profile_id(api: &mut Api, p: &str) -> Result<String> {
    let list = api.get("/api/v1/access/profiles").await?;
    let found = list.as_array().into_iter().flatten().find(|x| x["id"] == p || x["name"].as_str() == Some(p));
    match found.and_then(|x| x["id"].as_str()) {
        Some(id) => Ok(id.to_owned()),
        None => Err(crate::error::CliError::new(crate::error::Exit::NotFound, format!("no access profile `{p}`"))),
    }
}

/// `cluster:<name>` and `server:<name>` get the id instead of the name; other
/// scopes pass through.
pub(super) async fn scope(api: &mut Api, s: String) -> Result<String> {
    Ok(match s.split_once(':') {
        Some(("cluster", c)) => format!("cluster:{}", cluster_id(api, c).await?),
        // An id goes to the server as it is: the node list may be out of reach.
        Some(("server", n)) if !looks_like_id(n) => format!("server:{}", node_id(api, n).await?),
        _ => s,
    })
}

/// A group id, or a group name looked up in the list.
pub(super) async fn group_id(api: &mut Api, g: &str) -> Result<String> {
    let list = api.get("/api/v1/access/groups").await?;
    let found = list
        .as_array()
        .into_iter()
        .flatten()
        .find(|x| x["id"] == g || x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(g)));

    match found.and_then(|x| x["id"].as_str()) {
        Some(id) => Ok(id.to_owned()),
        None => Err(crate::error::CliError::new(crate::error::Exit::NotFound, format!("no group `{g}`"))),
    }
}

/// What an assignment gives, as people say it.
pub(super) struct Named {
    /// The person or the group.
    pub who: String,
    /// The profile and the scope.
    pub what: String,
}

/// The part of an assignment that says who has what where.
#[derive(Deserialize)]
pub(super) struct Assignment {
    id: String,
    user_id: Option<String>,
    group_id: Option<String>,
    profile_id: String,
    scope: Scope,
}

#[derive(Deserialize)]
struct Scope {
    kind: String,
    id: String,
}

/// The lists that know the names. Best effort: without access to one of them
/// the ids stay.
#[derive(Default)]
pub(super) struct Names {
    pub users: Value,
    pub groups: Value,
    pub profiles: Value,
    pub nodes: HashMap<String, String>,
}

impl Names {
    async fn load(api: &mut Api) -> Self {
        Self {
            users: api.get("/api/v1/users").await.unwrap_or(Value::Null),
            groups: api.get("/api/v1/access/groups").await.unwrap_or(Value::Null),
            profiles: api.get("/api/v1/access/profiles").await.unwrap_or(Value::Null),
            nodes: node_names(api).await,
        }
    }
}

/// Names for the assignment `id`; `None` when it is not among those the
/// caller sees.
pub(super) async fn assignment(api: &mut Api, id: &str) -> Result<Option<Named>> {
    let list = Vec::<Assignment>::deserialize(api.get("/api/v1/access/assignments").await?)?;

    let Some(a) = list.into_iter().find(|a| a.id == id) else {
        return Ok(None);
    };

    Ok(Some(named(&a, &Names::load(api).await)))
}

pub(super) fn named(a: &Assignment, names: &Names) -> Named {
    let who = match (&a.group_id, &a.user_id) {
        (Some(g), _) => name_in(&names.groups, g, "name"),
        (None, Some(u)) => name_in(&names.users, u, "username"),
        // The server knows no such assignment.
        (None, None) => &a.id,
    };

    let profile = name_in(&names.profiles, &a.profile_id, "name");

    let scope = if a.scope.kind == "server" {
        format!("node {}", names.nodes.get(&a.scope.id).unwrap_or(&a.scope.id))
    } else {
        format!("{} {}", a.scope.kind, a.scope.id)
    };

    Named { who: who.to_owned(), what: format!("{profile} on {scope}") }
}

/// The `field` of the item `id` of `list`, else the id.
fn name_in<'a>(list: &'a Value, id: &'a str, field: &str) -> &'a str {
    let found = list.as_array().into_iter().flatten().find(|x| x["id"] == id);

    found.and_then(|x| x[field].as_str()).filter(|n| !n.is_empty()).unwrap_or(id)
}
