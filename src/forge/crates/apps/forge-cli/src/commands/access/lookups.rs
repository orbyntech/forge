//! Shared helpers: printing a result, naming users and resolving profile
//! names and scopes.

use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::{cluster_id, looks_like_id};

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

/// `cluster:<name>` becomes `cluster:<id>`; other scopes pass through.
pub(super) async fn scope(api: &mut Api, s: String) -> Result<String> {
    Ok(match s.split_once(':') {
        Some(("cluster", c)) => format!("cluster:{}", cluster_id(api, c).await?),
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
