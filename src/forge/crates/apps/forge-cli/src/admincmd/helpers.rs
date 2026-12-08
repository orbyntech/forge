//! Shared helpers: lookups, ids, secrets from stdin and token restrictions.

use std::io::{IsTerminal, Read as _};

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::cmds::resolve_node;
pub(crate) use crate::encode::enc;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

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

/// A JSON document from `@file.json`, `@-` (stdin) or inline text.
pub(crate) fn read_json(spec: &str) -> Result<Value> {
    let text = match spec {
        "@-" => std::io::read_to_string(std::io::stdin())?,
        s if s.starts_with('@') => {
            std::fs::read_to_string(&s[1..]).map_err(|e| CliError::usage(format!("{}: {e}", &s[1..])))?
        }
        s => std::fs::read_to_string(s).map_err(|e| CliError::usage(format!("{s}: {e}")))?,
    };

    serde_json::from_str(&text).map_err(|e| CliError::usage(format!("{spec} is not valid JSON: {e}")))
}

/// Reads `--file` and checks it against the server's own schema for
/// `method path` before anything is sent (D-077). A server without the
/// schema, or an untyped operation, is not checked.
pub(crate) async fn file_body(api: &mut Api, method: &str, path: &str, file: &str) -> Result<Value> {
    let body = read_json(file)?;
    check_body(api, method, path, &body).await?;

    Ok(body)
}

/// Checks `body` against the server's schema for `method path` (D-077), so a
/// body built from flags fails as early and as precisely as one from a file.
pub(crate) async fn check_body(api: &mut Api, method: &str, path: &str, body: &Value) -> Result<()> {
    if let Ok(doc) = api.get("/api/openapi.json").await {
        crate::schemacheck::validate(&doc, method, path, body)?;
    }

    Ok(())
}

/// A secret from stdin (never from a flag, so it stays out of shell history
/// and process lists). One trailing newline is dropped.
pub(crate) fn secret_from_stdin(what: &str) -> Result<String> {
    if std::io::stdin().is_terminal() {
        return Err(CliError::usage(format!(
            "pipe the {what} on stdin (it is never taken from a flag), e.g. `… --password-stdin < file`"
        )));
    }

    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s)?;
    let s = s.strip_suffix('\n').map(|t| t.strip_suffix('\r').unwrap_or(t)).unwrap_or(&s).to_owned();
    if s.is_empty() {
        return Err(CliError::usage(format!("the {what} on stdin is empty")));
    }

    Ok(s)
}

/// A token's `restrictions` from `--allow <kind>:<id>=<action>[,…]` flags
/// (personal and service-account tokens alike); `None` without any.
pub(crate) async fn restrictions(api: &mut Api, allow: &[String]) -> Result<Option<Value>> {
    if allow.is_empty() {
        return Ok(None);
    }

    let mut grants = Vec::new();

    for a in allow {
        let Some((scope, actions)) = a.split_once('=') else {
            return Err(crate::error::CliError::new(
                crate::error::Exit::Usage,
                format!("--allow `{a}`: expected <kind>:<id>=<action>[,<action>…]"),
            ));
        };

        let scope = match scope.split_once(':') {
            Some(("cluster", c)) => format!("cluster:{}", cluster_id(api, c).await?),
            _ => scope.to_owned(),
        };

        grants.push(grant(scope, actions));
    }

    Ok(Some(json!(grants)))
}

/// One entry of a token's `restrictions`: `actions` is the comma-separated
/// list after the `=` of an `--allow` flag.
pub(crate) fn grant(scope: String, actions: &str) -> Value {
    let actions: Vec<&str> = actions.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();

    json!({ "scope": scope, "actions": actions })
}

/// The yes/no flags of a new token.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TokenFlags {
    /// A token that never expires.
    pub never_expires: bool,
    /// May run MFA-guarded actions without a prompt.
    pub elevated: bool,
}

/// The body of `POST /api/v1/api-keys` and `/service-accounts/{id}/tokens`.
/// `elevated` and `restrictions` are sent only when set.
pub(crate) fn token_body(
    name: String,
    expires_days: Option<u32>,
    flags: TokenFlags,
    restrictions: Option<Value>,
) -> Result<Value> {
    let mut body = json!({ "name": name, "expires_days": expires_days, "never_expires": flags.never_expires });

    if flags.elevated {
        body["elevated"] = json!(true);
    }

    if let Some(r) = restrictions {
        body["restrictions"] = r;
    }

    Ok(body)
}
