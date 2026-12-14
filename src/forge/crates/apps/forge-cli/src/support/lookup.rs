//! Looking things up by id or name: list items, clusters, projects and nodes.

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
pub(crate) use crate::encode::enc;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::resolve_node;

pub(crate) fn show(g: &Global, v: &Value, cols: Option<&[Col]>) -> Result<()> {
    out::result(g.output, v, cols);
    Ok(())
}

pub(crate) fn looks_like_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes().filter(|&b| b == b'-').count() == 4
        && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The array at `pointer` (or the value itself when it is an array).
pub(crate) fn rows(v: &Value, pointer: &str) -> Value {
    if pointer.is_empty() { v.clone() } else { v.pointer(pointer).cloned().unwrap_or_else(|| json!([])) }
}

/// One item of a list by id or by one of `fields`: exactly one match, never the first.
pub(crate) async fn resolve(
    api: &mut Api,
    list: &str,
    pointer: &str,
    fields: &[&str],
    what: &str,
    needle: &str,
) -> Result<Value> {
    let all = rows(&api.get(list).await?, pointer);
    pick(&all, fields, what, needle)
}

/// The one item of `all` whose id, or one of `fields` (case-insensitive), is `needle`.
pub(crate) fn pick(all: &Value, fields: &[&str], what: &str, needle: &str) -> Result<Value> {
    let items: Vec<&Value> = all.as_array().into_iter().flatten().collect();
    if let Some(hit) = items.iter().find(|i| i["id"].as_str() == Some(needle)) {
        return Ok((*hit).clone());
    }

    let m: Vec<&&Value> = items
        .iter()
        .filter(|i| fields.iter().any(|f| i[*f].as_str().is_some_and(|s| s.eq_ignore_ascii_case(needle))))
        .collect();

    match m.as_slice() {
        [one] => Ok((**one).clone()),
        [] => Err(CliError::new(Exit::NotFound, format!("no {what} `{needle}` that you can see"))),
        many => Err(CliError::usage(format!(
            "`{needle}` matches {} {what}s; use an id: {}",
            many.len(),
            many.iter().filter_map(|i| i["id"].as_str()).collect::<Vec<_>>().join(", ")
        ))
        .with_code("ambiguous")),
    }
}

pub(crate) fn id_of(v: &Value) -> String {
    v["id"].as_str().unwrap_or_default().to_owned()
}

pub(crate) async fn cluster_id(api: &mut Api, c: &str) -> Result<String> {
    if looks_like_id(c) {
        return Ok(c.to_owned());
    }

    Ok(id_of(&resolve(api, "/api/v1/clusters", "", &["name", "abbr"], "cluster", c).await?))
}

/// A project (the console's *Service*, D-102) by id or name.
pub(crate) async fn project_id(api: &mut Api, g: &str) -> Result<String> {
    if looks_like_id(g) {
        return Ok(g.to_owned());
    }

    Ok(id_of(&resolve(api, "/api/v1/projects", "", &["name"], "project", g).await?))
}

pub(crate) async fn node_id(api: &mut Api, n: &str) -> Result<String> {
    Ok(id_of(&resolve_node(api, n).await?))
}

/// Adds `node` (hostname, else display name, else the id) to each row from
/// its `field` server id. Best effort: without access to the node list the
/// ids stay.
pub(crate) async fn add_node_names(api: &mut Api, rows: &mut [Value], field: &str) {
    let names = node_names(api).await;

    for r in rows {
        let id = r[field].as_str().unwrap_or_default().to_owned();
        r["node"] = json!(names.get(&id).cloned().unwrap_or(id));
    }
}

/// Server id → node name, for display.
pub(crate) async fn node_names(api: &mut Api) -> std::collections::HashMap<String, String> {
    let all = api.get("/api/v1/servers").await.unwrap_or(Value::Null);
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let name =
                s["hostname"].as_str().filter(|d| !d.is_empty()).or_else(|| s["display_name"].as_str())?.to_owned();
            Some((s["id"].as_str()?.to_owned(), name))
        })
        .collect()
}

/// Adds `cluster` (the cluster's name, else its id) to each row from its
/// `cluster_id`, with one call for the whole list. Best effort: without
/// access to the cluster list the ids stay; a row without a cluster keeps
/// `null`.
pub(crate) async fn add_cluster_names(api: &mut Api, rows: &mut [Value]) {
    // A failed lookup only costs the names, so the ids are shown instead.
    let all = api.get("/api/v1/clusters").await.unwrap_or(Value::Null);
    let names: std::collections::HashMap<&str, &str> =
        all.as_array().into_iter().flatten().filter_map(|c| Some((c["id"].as_str()?, c["name"].as_str()?))).collect();

    for r in rows {
        let name = r["cluster_id"].as_str().map(|id| names.get(id).copied().unwrap_or(id).to_owned());
        r["cluster"] = Value::from(name);
    }
}

/// Replaces each row's `created_by` principal (`{"type","id"}`) with the
/// user's name, with one call for the whole list. Best effort: without
/// access to the user list, or for a non-user principal, it shows `type:id`.
pub(crate) async fn add_creator_names(api: &mut Api, rows: &mut [Value]) {
    // A failed lookup only costs the names, so `type:id` is shown instead.
    let all = api.get("/api/v1/users").await.unwrap_or(Value::Null);
    let list = if all.is_array() { &all } else { &all["users"] };
    let names: std::collections::HashMap<&str, &str> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| {
            let name = u["username"].as_str().filter(|n| !n.is_empty()).or_else(|| u["email"].as_str())?;
            Some((u["id"].as_str()?, name))
        })
        .collect();

    for r in rows {
        let p = &r["created_by"];

        let Some(id) = p["id"].as_str() else {
            continue;
        };

        let kind = p["type"].as_str().unwrap_or("principal");

        let shown = match names.get(id) {
            Some(n) if kind == "user" => (*n).to_owned(),
            _ => format!("{kind}:{id}"),
        };

        r["created_by"] = Value::from(shown);
    }
}
