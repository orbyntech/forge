//! How services, instances and approvals are summarised for output.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::api::Api;
use crate::appspec::{self, AppFlags};
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};

/// The node of a service placed on exactly one node, for commands whose
/// `--node` may then be left out.
pub(crate) fn only_node(a: &Value, app: &str, names: &HashMap<String, String>) -> Result<String> {
    let nodes: Vec<&str> =
        a["instances"].as_array().into_iter().flatten().filter_map(|i| i["server_id"].as_str()).collect();

    match nodes.as_slice() {
        [one] => Ok((*one).to_owned()),
        [] => Err(CliError::usage(format!(
            "service {app} is not placed on any node; run `forge services place {app} --node <node>` first"
        ))),
        _ => Err(CliError::usage(format!(
            "service {app} runs on {} nodes ({}); pass --node <node>",
            nodes.len(),
            nodes.iter().map(|n| named(n, names)).collect::<Vec<_>>().join(", ")
        ))),
    }
}

fn named<'a>(node: &'a str, names: &'a HashMap<String, String>) -> &'a str {
    names.get(node).map_or(node, String::as_str)
}

/// Why the service cannot be deleted yet: the nodes it is still on, with the
/// commands that take it off them. The server refuses such a delete too; this
/// says so before anybody types a name.
pub(crate) fn not_deletable(a: &Value, app: &str, names: &HashMap<String, String>) -> Option<CliError> {
    let nodes: Vec<&str> = a["instances"]
        .as_array()?
        .iter()
        .filter(|i| i["status"] != "pending")
        .filter_map(|i| i["server_id"].as_str())
        .map(|n| named(n, names))
        .collect();

    if nodes.is_empty() {
        return None;
    }

    let commands: Vec<String> = nodes.iter().map(|n| format!("  forge services remove {app} --node {n}")).collect();

    Some(CliError::new(
        Exit::Conflict,
        format!("{app} is still on {}; take it off first:\n{}", nodes.join(", "), commands.join("\n")),
    ))
}

/// The service's own name, for a question about it; `given` (what the person
/// passed, perhaps an id) when the server sent none.
pub(crate) fn service_name(a: &Value, given: &str) -> String {
    let name = a["name"].as_str().or_else(|| a["app"]["name"].as_str());

    name.unwrap_or(given).to_owned()
}

pub(crate) fn service_id(a: &Value) -> String {
    a["id"].as_str().or_else(|| a["app"]["id"].as_str()).unwrap_or_default().to_owned()
}

/// Instances that run now, or that are a one-off task that is done. `state` is what the node last reported (`active`
/// for a systemd unit or a running container); `status` is Forge's
/// lifecycle (`pending`, `deployed`, `failed`, …) and says nothing about it.
pub(crate) fn running_count(instances: &[Value]) -> usize {
    instances.iter().filter(|i| matches!(i["state"].as_str(), Some("running" | "active" | "completed"))).count()
}

/// What a deploy installs first, from the jobs it started: one line naming
/// the packages, or `None` when every node had what the service needs.
pub(crate) fn install_note(started: &Value) -> Option<String> {
    let installs: Vec<&Value> =
        started.as_array().into_iter().flatten().filter(|j| j["kind"] == "package.action").collect();

    if installs.is_empty() {
        return None;
    }

    let mut names: Vec<&str> = installs.iter().filter_map(|j| j["payload"]["package"].as_str()).collect();
    names.sort_unstable();
    names.dedup();

    Some(format!(
        "Installing what the nodes lack first ({}): {} install job(s). The deploy jobs wait for them.",
        if names.is_empty() { "runtimes".to_owned() } else { names.join(", ") },
        installs.len()
    ))
}

/// Secret values of `--secret-env`. A bare `KEY` reads stdin, which
/// `--file @-` already uses for the definition.
pub(crate) fn secrets_for(flags: &AppFlags, file: Option<&str>) -> Result<Vec<(String, String)>> {
    use std::io::IsTerminal as _;
    let specs = appspec::parse_secret_env(&flags.secret_env)?;

    appspec::read_secrets(&specs, || {
        if file == Some("@-") {
            return Err(CliError::usage(
                "--file @- and --secret-env KEY both read stdin; give the secret as `KEY=@<file>`",
            ));
        }

        if std::io::stdin().is_terminal() {
            return Err(CliError::usage(
                "pipe the secret value on stdin (it is never taken from a flag), or pass `--secret-env KEY=@<file>`",
            ));
        }

        Ok(std::io::read_to_string(std::io::stdin())?)
    })
}

/// Environment id → name, for display (best effort).
pub(crate) async fn environment_names(api: &mut Api) -> std::collections::HashMap<String, String> {
    let all = api.get("/api/v1/environments").await.unwrap_or(Value::Null);
    all.as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| Some((n["id"].as_str()?.to_owned(), n["name"].as_str()?.to_owned())))
        .collect()
}

pub(crate) const INSTANCE_COLS: &[Col] =
    &[("NODE", "/node"), ("ROLE", "/role"), ("STATUS", "/status"), ("STATE", "/state"), ("ERROR", "/last_error")];

/// Instances with node names instead of server ids.
pub(crate) fn instance_rows(v: &Value, names: &std::collections::HashMap<String, String>) -> Vec<Value> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|i| {
            let sid = i["server_id"].as_str().unwrap_or_default();
            json!({
                "node": names.get(sid).cloned().unwrap_or_else(|| sid.to_owned()),
                "role": i["role"],
                "status": i["status"],
                "state": i["state"],
                "last_error": i["last_error"],
            })
        })
        .collect()
}

/// Spec fields that only containers use (the server refuses them for
/// services and jobs).
pub(crate) const CONTAINER_ONLY: &[&str] = &[
    "image",
    "entrypoint",
    "volumes",
    "ports",
    "labels",
    "hostname",
    "user",
    "extra_hosts",
    "read_only",
    "healthcheck",
    "log_max_mb",
    "stop_timeout_secs",
];

/// `forge services show` for people: what runs, where it lives on the node and
/// one line per instance with the node's name.
/// One line per node: "approved privileged by X at T", and whether a
/// webhook or watched tag may still deploy with it.
pub(crate) fn approval_lines(a: &Value, names: &std::collections::HashMap<String, String>) -> Vec<String> {
    a.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let node = r["server_id"].as_str().unwrap_or("?");
            let node = names.get(node).map_or(node, String::as_str);
            let at = r["at"].as_i64().map_or_else(|| "?".to_owned(), out::local_datetime);

            let state = match (r["current"].as_bool(), r["verified"].as_bool()) {
                (Some(true), _) => "matches the definition",
                (_, Some(false)) => "void: the definition changed, or MFA is required and none was verified",
                _ => "void: the definition changed, or the approval expired",
            };

            // An elevated key stands in for a person's second factor.
            let proof = if r["proof"] == "elevated_token" { ", with an elevated key" } else { "" };
            let until = r["expires_at"].as_i64().map_or_else(String::new, |t| {
                format!(", for webhooks and tag watches until {}", out::local_datetime(t))
            });

            // `by` is a principal: `{"type": "user", "id": …}`.
            let by = match (r["by"]["type"].as_str(), r["by"]["id"].as_str()) {
                (Some(t), Some(id)) => format!("{t}:{id}"),
                _ => r["by"].as_str().unwrap_or("?").to_owned(),
            };

            format!("{node}: approved by {by}{proof} at {at} ({state}{until})")
        })
        .collect()
}

/// A watched tag as people read it: interval, window, last check and result.
pub(crate) fn watch_summary(w: &Value) -> Value {
    let window = w["window"].as_object().map(|o| {
        let hm = |m: &Value| m.as_u64().map_or_else(String::new, |m| format!("{:02}:{:02}", m / 60, m % 60));
        format!("{}-{} UTC", hm(&o["start"]), hm(&o["end"]))
    });

    json!({
        "every_minutes": w["interval_minutes"],
        "window": window,
        "last_check": w["checked_at"].as_i64().map(out::local_datetime),
        "result": w["result"],
        "registry_digest": w["digest"],
        "deployed_digest": w["deployed_digest"],
        "failures": w["failures"],
        "error": w["last_error"],
    })
}

pub(crate) fn app_summary(
    v: &Value,
    names: &std::collections::HashMap<String, String>,
    ns_names: &std::collections::HashMap<String, String>,
) -> Value {
    let runtime = v["runtime"].as_str().unwrap_or_default();
    let name = v["name"].as_str().unwrap_or_default();
    let ns_id = v["environment_id"].as_str().unwrap_or_default();
    let ns = v["spec"]["environment"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| ns_names.get(ns_id).cloned())
        // A grant on the service alone: the service names its environment.
        .or_else(|| v["environment_name"].as_str().map(str::to_owned))
        .unwrap_or_else(|| ns_id.to_owned());
    let mut s = serde_json::Map::new();
    s.insert("name".into(), json!(name));
    s.insert("id".into(), v["id"].clone());
    s.insert("runtime".into(), json!(runtime));
    s.insert("environment".into(), json!(ns));

    if runtime != "container" {
        // An adopted unit keeps its own name.
        let unit = v["adopted_from"].as_str().filter(|u| !u.is_empty()).map(str::to_owned);
        s.insert("unit".into(), json!(unit.unwrap_or_else(|| format!("forge-app-{ns}-{name}.service"))));
        s.insert("folder".into(), json!(forge_catalog::apps::app_home(&ns, name)));
        s.insert(
            "user".into(),
            json!(forge_catalog::apps::app_user_candidates(&ns, name).into_iter().next().unwrap_or_default()),
        );
    }

    let mut spec = serde_json::Map::new();

    for (k, x) in v["spec"].as_object().into_iter().flatten() {
        let hidden = matches!(k.as_str(), "name" | "runtime" | "environment" | "env")
            || (runtime != "container" && CONTAINER_ONLY.contains(&k.as_str()));

        let empty = match x {
            Value::Null => true,
            Value::String(t) => t.is_empty(),
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
            Value::Number(n) => n.as_u64() == Some(0),
            Value::Bool(b) => !b,
        };

        if !hidden && !empty {
            spec.insert(k.clone(), x.clone());
        }
    }

    s.insert("spec".into(), Value::Object(spec));
    let env: Vec<String> = v["env"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let key = e["key"].as_str().unwrap_or("?");

            if e["secret"] == true {
                format!("{key}=(secret)")
            } else {
                format!("{key}={}", e["value"].as_str().unwrap_or_default())
            }
        })
        .collect();
    s.insert("env".into(), json!(env));
    s.insert("instances".into(), Value::Array(instance_rows(&v["instances"], names)));
    s.insert("updated_at".into(), v["updated_at"].clone());

    // A vault item it mounts as a file changed since its last deploy (D-179).
    if !v["secrets_changed_at"].is_null() {
        s.insert("redeploy".into(), json!("needed: a vault item it mounts as a file changed; deploy it again"));
    }

    Value::Object(s)
}

/// Log lines from a `logs` or `follow` result (`{lines}` or text).
pub(crate) fn log_text(r: &Value) -> String {
    match r {
        Value::String(s) => s.clone(),
        Value::Object(_) => r["lines"].as_str().or_else(|| r["output"].as_str()).unwrap_or_default().to_owned(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
