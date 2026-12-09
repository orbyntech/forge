//! Resolving names to ids.

use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::support::lookup::{enc, looks_like_id, node_id, pick};

use super::*;

pub(crate) fn with_workspace(base: &str, workspace: Option<&str>) -> String {
    match workspace {
        Some(w) => format!("{base}?workspace={}", enc(w)),
        None => base.to_owned(),
    }
}

/// One channel or policy by id, or by its name among those of the workspace.
pub(crate) async fn resolve(api: &mut Api, base: &str, what: &str, needle: &str) -> Result<Value> {
    if looks_like_id(needle) {
        return api.get(&format!("{base}/{}", enc(needle))).await;
    }

    pick(&api.get(base).await?, &["name"], what, needle)
}

pub(crate) fn id_of(v: &Value) -> &str {
    v["id"].as_str().unwrap_or_default()
}

pub(crate) fn name_of<'a>(v: &'a Value, typed: &'a str) -> &'a str {
    v["name"].as_str().unwrap_or(typed)
}

/// The ids of channels given by id or name.
pub(crate) async fn channel_ids(api: &mut Api, channels: &[String]) -> Result<Vec<String>> {
    if channels.iter().all(|c| looks_like_id(c)) {
        return Ok(channels.to_vec());
    }

    let all = api.get(CHANNELS).await?;

    channels.iter().map(|c| pick(&all, &["name"], "notification channel", c).map(|c| id_of(&c).to_owned())).collect()
}

/// The id of the vault item `--secret-item` names (id or name).
pub(crate) async fn secret_item_id(api: &mut Api, item: Option<&str>) -> Result<Option<String>> {
    match item {
        None => Ok(None),
        Some(i) if looks_like_id(i) => Ok(Some(i.to_owned())),
        Some(i) => {
            let all = api.get(VAULT_ITEMS).await?;
            Ok(Some(id_of(&pick(&all, &["name"], "vault item", i)?).to_owned()))
        }
    }
}

/// The ids `--email-channel` and `--email-user` name: the channel by id or
/// name, users by id, username or email.
pub(crate) async fn people_ids(api: &mut Api, f: &PolicyFlags) -> Result<People> {
    let channel = match &f.email_channel {
        Some(c) => channel_ids(api, std::slice::from_ref(c)).await?.pop(),
        None => None,
    };

    let users = if f.email_users.iter().all(|u| looks_like_id(u)) {
        f.email_users.clone()
    } else {
        let all = api.get(USERS).await?;
        f.email_users
            .iter()
            .map(|u| {
                if looks_like_id(u) {
                    Ok(u.clone())
                } else {
                    pick(&all, &["username", "email"], "user", u).map(|v| id_of(&v).to_owned())
                }
            })
            .collect::<Result<Vec<_>>>()?
    };

    Ok(People { channel, users })
}

/// The ids `--scope-id` names: nodes by id, host name or name; services by id.
pub(crate) async fn scope_ids(api: &mut Api, f: &PolicyFlags) -> Result<Vec<String>> {
    if f.scope != Some(ScopeKind::Servers) {
        return Ok(f.scope_ids.clone());
    }

    let mut ids = Vec::with_capacity(f.scope_ids.len());

    for s in &f.scope_ids {
        ids.push(if looks_like_id(s) { s.clone() } else { node_id(api, s).await? });
    }

    Ok(ids)
}
