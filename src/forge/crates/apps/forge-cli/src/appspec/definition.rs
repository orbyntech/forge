//! A stored service's definition and merging a patch over it.

use serde_json::{Map, Value, json};

use crate::error::{CliError, Result};

/// Spec fields of a stored service that are not part of a definition:
/// the server fills `environment` itself, and the health policy has its own
/// endpoint (an update keeps it).
pub(super) const NOT_DEFINITION: &[&str] = &["environment", "health", "name", "runtime", "env", "stack"];

/// The definition (`AppInput`) of a stored service, as `GET
/// /services/{id}` returns it. Secret variables keep their stored value:
/// they are sent without one.
pub fn definition(app: &Value) -> Value {
    let mut d = Map::new();
    d.insert("runtime".into(), app["runtime"].clone());

    // Sent back on update: the server refuses it (409) if someone saved in
    // between, instead of overwriting their change.
    if app["version"].is_i64() {
        d.insert("version".into(), app["version"].clone());
    }

    for (k, v) in app["spec"].as_object().into_iter().flatten() {
        if !NOT_DEFINITION.contains(&k.as_str()) && !v.is_null() {
            d.insert(k.clone(), v.clone());
        }
    }

    let env: Vec<Value> = app["env"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            if e["secret"] == true {
                json!({ "key": e["key"], "secret": true })
            } else {
                json!({ "key": e["key"], "value": e["value"].as_str().unwrap_or_default() })
            }
        })
        .collect();
    d.insert("env".into(), Value::Array(env));

    Value::Object(d)
}

/// The definition in a `--file`. A file made with `forge -o json services
/// show` holds the stored service, with its settings under `spec` and
/// perhaps inside the CLI's `result`: it becomes the flat definition, with
/// its name and environment. Any other file is returned as it is.
pub fn from_file(file: Value) -> Value {
    let stored = if file["schema"].is_string() && file["result"].is_object() { &file["result"] } else { &file };

    if !stored["spec"].is_object() {
        return file;
    }

    let mut out = definition(stored);

    for key in ["name", "environment_id"] {
        if stored[key].is_string() {
            out[key] = stored[key].clone();
        }
    }

    out
}

/// Whether the definition already holds `key` as a sealed variable.
/// Whether the stored variable `key` is sealed; `None` when there is none.
pub(super) fn env_secret(body: &Map<String, Value>, key: &str) -> Option<bool> {
    let list = body.get("env").and_then(Value::as_array)?;

    list.iter().find(|e| e["key"] == key).map(|e| e["secret"] == true)
}

/// `stored` (a [`definition`]) with the fields of `patch` put over it:
/// top-level fields are replaced, `env` entries are set by `key` and the
/// other variables stay. A `version` in the patch is ignored, so the stored
/// one still guards against a concurrent save.
pub fn merge_definition(stored: Value, patch: Value) -> Result<Value> {
    let Value::Object(patch) = patch else {
        return Err(CliError::usage("the --merge file must be a JSON object"));
    };

    let mut out = stored;

    let Some(b) = out.as_object_mut() else {
        return Err(CliError::usage("the stored definition is not a JSON object"));
    };

    for (k, v) in patch {
        match k.as_str() {
            "version" => {}
            "env" => {
                let Value::Array(list) = v else {
                    return Err(CliError::usage("`env` must be a list of {key, value, secret}"));
                };

                for e in list {
                    set_env(b, e);
                }
            }
            _ => {
                b.insert(k, v);
            }
        }
    }

    Ok(out)
}

/// A repeatable list flag without its empty values: `--volume ''` alone
/// clears the list.
pub(super) fn list_flag(values: &[String]) -> Vec<String> {
    values.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).map(str::to_owned).collect()
}

pub(super) fn set_env(body: &mut Map<String, Value>, entry: Value) {
    let list = body.entry("env").or_insert_with(|| json!([]));
    if !list.is_array() {
        *list = json!([]);
    }

    if let Some(list) = list.as_array_mut() {
        match list.iter_mut().find(|e| e["key"] == entry["key"]) {
            Some(slot) => *slot = entry,
            None => list.push(entry),
        }
    }
}
