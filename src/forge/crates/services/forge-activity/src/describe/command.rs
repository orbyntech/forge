//! What an `agent.command` job does, in words.

use forge_core::activity::ActivityCategory as Cat;
use serde_json::Value;

use super::{safe_name, text, verb};

/// The title and category of the command, and the name of the site it is about.
pub(super) fn command(cmd: &Value) -> (String, Cat) {
    let op = cmd.pointer("/op/op").or_else(|| cmd.get("op")).and_then(Value::as_str).unwrap_or("");

    match text(cmd, "type") {
        "ping" => ("Check the connection".into(), Cat::Health),
        "collect_facts" => ("Read system facts".into(), Cat::Health),
        "service_status" => (named("Check the system service", text(cmd, "name")), Cat::Health),
        "container" => (container(op, cmd), Cat::Container),
        "probe" => ("Test connectivity".into(), Cat::Network),
        "ingress" => (ingress(op).into(), Cat::Network),
        "site" => site(cmd),
        "package" => {
            (format!("{} {}", verb(text(cmd, "action")), super::package_name(text(cmd, "package"))), Cat::Package)
        }
        "dns" => (
            if matches!(op, "zones" | "records") { "Read DNS records" } else { "Change DNS records" }.into(),
            Cat::Network,
        ),
        "fabric" => (
            if matches!(op, "key" | "status") { "Check the cluster network" } else { "Change the cluster network" }
                .into(),
            Cat::Network,
        ),
        "processes" => ("Read the process list".into(), Cat::Node),
        "process" => ("Change a process".into(), Cat::Node),
        "names" => ("Update host names".into(), Cat::Network),
        "terminal_account" => ("Set up a terminal account".into(), Cat::Node),
        other => (named("Run", &other.replace('_', " ")), Cat::Node),
    }
}

fn named(what: &str, name: &str) -> String {
    if name.is_empty() { what.to_owned() } else { format!("{what} {name}") }
}

fn container(op: &str, cmd: &Value) -> String {
    match op {
        "list" | "info" | "images" => "List containers".into(),
        "logs" => "Read container logs".into(),
        "stats" | "runtime" => "Read container usage".into(),
        "inspect" => "Inspect a container".into(),
        "pull" => named("Pull image", text(cmd, "image")),
        _ => match safe_name(text(cmd, "id")) {
            Some(name) => format!("{} container {name}", verb(op)),
            None => format!("{} container", verb(op)),
        },
    }
}

fn ingress(op: &str) -> &'static str {
    match op {
        "status" => "Check the ingress",
        "network_inspect" => "Check the ingress network",
        "network_ensure" => "Set up the ingress network",
        "apply" => "Apply the ingress configuration",
        "remove" => "Remove the ingress",
        _ => "Change the ingress",
    }
}

fn site(cmd: &Value) -> (String, Cat) {
    let name = cmd.pointer("/spec/name").and_then(Value::as_str).unwrap_or("site");

    match text(cmd, "action") {
        "apply" => (format!("Publish {name}"), Cat::Site),
        "remove" => (format!("Remove {name} from the edge"), Cat::Site),
        "renew" => (format!("Renew the certificate of {name}"), Cat::Certificate),
        "clear_cache" => (format!("Clear the cache of {name}"), Cat::Site),
        "access_log" | "error_log" => (format!("Read the logs of {name}"), Cat::Site),
        _ => (format!("Check {name}"), Cat::Site),
    }
}
