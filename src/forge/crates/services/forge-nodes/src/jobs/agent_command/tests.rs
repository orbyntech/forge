use forge_core::Action;
use serde_json::json;

use super::{required_action, split_transient};

#[test]
fn runtime_reads_a_bounded_batch() {
    use super::{Command, Value, parse_command};

    let cmd = |ids: Value| json!({ "type": "container", "op": "runtime", "ids": ids });
    let Ok(Command::ContainerAction(c)) = parse_command(&cmd(json!(["web", "db"]))) else { panic!("parsed") };
    assert_eq!(c.ids, ["web", "db"]);
    assert!(parse_command(&cmd(json!([]))).is_err());
    let many: Vec<String> = (0..=forge_proto::messages::MAX_RUNTIME_IDS).map(|i| format!("c{i}")).collect();
    assert!(parse_command(&cmd(json!(many))).is_err());
    assert_eq!(required_action(&json!({ "command": cmd(json!(["web"])) })), Action::ServerManage);
}

#[test]
fn revealing_container_env_is_its_own_action_and_never_persisted() {
    let plain = json!({ "command": { "type": "container", "op": "inspect", "id": "web" } });
    let reveal = json!({ "command": { "type": "container", "op": "inspect", "id": "web", "reveal_env": true } });
    let other = json!({ "command": { "type": "container", "op": "stats", "id": "web", "reveal_env": true } });
    assert_eq!(required_action(&plain), Action::ServerManage);
    assert_eq!(required_action(&reveal), Action::ContainerInspectEnv);
    assert_eq!(required_action(&other), Action::ServerManage, "only inspect carries values");
    let mut out = json!({ "id": "web", "env_keys": ["A"], "env": [{ "key": "A", "value": "1" }] });
    assert!(split_transient(&plain, &mut out.clone()).is_none());
    let secret = split_transient(&reveal, &mut out);
    assert_eq!(secret, Some(json!({ "env": [{ "key": "A", "value": "1" }] })));
    assert_eq!(out, json!({ "id": "web", "env_keys": ["A"] }), "persisted part keeps names only");
}

#[test]
fn site_and_ingress_commands_need_the_right_action() {
    let site = |action: &str, spec: serde_json::Value| {
        required_action(&json!({ "command": { "type": "site", "action": action, "spec": spec } }))
    };
    assert_eq!(site("status", json!({ "tls": "uploaded", "custom": "x" })), Action::ServerManage);
    assert_eq!(site("apply", json!({ "custom": "" })), Action::ProxyManage);
    assert_eq!(site("apply", json!({ "custom": "add_header X 1;" })), Action::ServerCommand);
    assert_eq!(site("renew", json!({ "custom": "add_header X 1;" })), Action::ServerCommand);
    assert_eq!(site("apply", json!({ "tls": "uploaded", "custom": "x" })), Action::CertificateUse);
    assert_eq!(site("remove", json!({ "tls": "uploaded", "custom": "x" })), Action::ProxyManage);

    // Static directories: only the endpoint flow (which checked the
    // approved roots) gets away with proxy.manage.
    let st = json!({ "command": { "type": "site", "action": "apply", "spec": { "kind": "static" } } });
    assert_eq!(required_action(&st), Action::ServerCommand);
    let rule = json!({ "command": { "type": "site", "action": "apply", "spec": { "rules": [{ "kind": "static" }] } } });
    assert_eq!(required_action(&rule), Action::ServerCommand);
    let mut flow = st.clone();
    flow[super::FROM_ENDPOINT] = json!("site-1");
    assert_eq!(required_action(&flow), Action::ProxyManage);
    assert_eq!(site("access_log", json!({})), Action::ServerManage);
    assert_eq!(site("clear_cache", json!({})), Action::ProxyManage);
    let ingress = |custom: &str| {
        required_action(
            &json!({ "command": { "type": "ingress", "op": { "op": "apply", "nginx": { "custom": custom } } } }),
        )
    };
    assert_eq!(ingress("  "), Action::ProxyManage);
    assert_eq!(ingress("gzip on;"), Action::ServerCommand);
}

/// The action each command needs, read from the raw payload, pinned for
/// well-formed and malformed payloads alike before the command is typed
/// (A2). Malformed ones keep the action they had, even where typed parsing
/// would reject them.
#[test]
fn required_actions_are_pinned_for_every_shape() {
    use Action::{ContainerInspectEnv, ContainerManage, ProxyManage, ServerCommand, ServerManage};

    let cmd = |c: serde_json::Value| json!({ "command": c });
    let cases = [
        // No command, or an unknown type: the fail-closed default.
        (json!({}), ServerCommand),
        (cmd(json!({})), ServerCommand),
        (cmd(json!({ "type": "x" })), ServerCommand),
        (cmd(json!({ "type": 5 })), ServerCommand),
        // Reads, with or without their fields.
        (cmd(json!({ "type": "ping" })), ServerManage),
        (cmd(json!({ "type": "collect_facts" })), ServerManage),
        (cmd(json!({ "type": "service_status" })), ServerManage),
        (cmd(json!({ "type": "probe" })), ServerManage),
        // DNS
        (cmd(json!({ "type": "dns", "op": { "op": "zones" } })), ServerManage),
        (cmd(json!({ "type": "dns", "op": { "op": "records" } })), ServerManage),
        (cmd(json!({ "type": "dns", "op": { "op": "set" } })), ProxyManage),
        (cmd(json!({ "type": "dns" })), ProxyManage),
        // Sites
        (cmd(json!({ "type": "site" })), ProxyManage),
        (cmd(json!({ "type": "site", "spec": { "custom": "x" } })), ServerCommand),
        (cmd(json!({ "type": "site", "action": "apply", "spec": { "tls": "Uploaded" } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "apply", "spec": { "tls": true } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "renew", "spec": { "tls": "uploaded" } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "apply", "spec": { "custom": "\u{2003}\n" } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "apply", "spec": { "custom": 7 } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "error_log", "spec": { "custom": "x" } })), ServerManage),
        (cmd(json!({ "type": "site", "action": "remove", "spec": { "custom": "x" } })), ProxyManage),
        (cmd(json!({ "type": "site", "action": "renew", "spec": { "kind": "static" } })), ProxyManage),
        (
            cmd(json!({ "type": "site", "action": "apply", "spec": { "rules": [5, { "kind": "static" }] } })),
            ServerCommand,
        ),
        (
            json!({ "from_endpoint": null, "command": { "type": "site", "action": "apply", "spec": { "kind": "static" } } }),
            ProxyManage,
        ),
        // Ingress
        (cmd(json!({ "type": "ingress", "op": { "op": "status" } })), ServerManage),
        (cmd(json!({ "type": "ingress", "op": { "op": "network_inspect" } })), ServerManage),
        (cmd(json!({ "type": "ingress", "op": { "op": "network_ensure" } })), ContainerManage),
        (cmd(json!({ "type": "ingress", "op": { "op": "remove", "nginx": { "custom": "x" } } })), ProxyManage),
        (cmd(json!({ "type": "ingress" })), ProxyManage),
        // Fabric: reads, even with fields that fail validation; the rest is privileged.
        (cmd(json!({ "type": "fabric", "op": { "op": "key", "iface": "../x" } })), ServerManage),
        (cmd(json!({ "type": "fabric", "op": { "op": "status" } })), ServerManage),
        (cmd(json!({ "type": "fabric", "op": { "op": "up" } })), ServerCommand),
        (cmd(json!({ "type": "fabric" })), ServerCommand),
        // Containers
        (cmd(json!({ "type": "container" })), ContainerManage),
        (cmd(json!({ "type": "container", "op": "bogus" })), ContainerManage),
        (cmd(json!({ "type": "container", "op": "pull" })), ContainerManage),
        (cmd(json!({ "type": "container", "op": "logs" })), ServerManage),
        (cmd(json!({ "type": "container", "op": "inspect", "reveal_env": "true" })), ServerManage),
        (cmd(json!({ "type": "container", "op": "inspect", "reveal_env": true })), ContainerInspectEnv),
    ];

    for (payload, action) in cases {
        assert_eq!(required_action(&payload), action, "{payload}");
    }
}

/// `parse_command`'s refusals reach callers: their texts and their order
/// (the site action before its spec) are pinned.
#[test]
fn parse_errors_are_pinned() {
    use super::parse_command;

    let max = forge_proto::messages::MAX_RUNTIME_IDS;
    let cases = [
        (json!({}), "unsupported command None".to_owned()),
        (json!({ "type": "x" }), "unsupported command Some(\"x\")".to_owned()),
        (json!({ "type": "service_status" }), "service_status needs `name`".to_owned()),
        (json!({ "type": "container" }), "unsupported container operation ``".to_owned()),
        (json!({ "type": "container", "op": "bogus" }), "unsupported container operation `bogus`".to_owned()),
        (json!({ "type": "container", "op": "runtime" }), format!("runtime needs 1 to {max} container ids")),
        (json!({ "type": "probe" }), "probe needs `targets`".to_owned()),
        (json!({ "type": "probe", "targets": [] }), "probe: between 1 and 32 targets".to_owned()),
        (json!({ "type": "dns" }), "dns needs `op`".to_owned()),
        (
            json!({ "type": "fabric" }),
            "invalid fabric operation: invalid type: null, expected internally tagged enum FabricOp".to_owned(),
        ),
        (
            json!({ "type": "fabric", "op": { "op": "key", "iface": "../x" } }),
            "\"../x\" is not a valid interface name".to_owned(),
        ),
        (
            json!({ "type": "ingress" }),
            "invalid ingress operation: invalid type: null, expected internally tagged enum IngressOp".to_owned(),
        ),
        (json!({ "type": "site", "action": "bad" }), "unsupported site action `bad`".to_owned()),
        (
            json!({ "type": "site", "action": "apply" }),
            "invalid site: invalid type: null, expected struct SiteSpec".to_owned(),
        ),
        (
            json!({ "type": "site", "action": "apply", "spec": { "name": "web", "domains": ["example.com"], "material": { "chain_pem": "c", "key_pem": "k" } } }),
            "at least one upstream (host:port) is required".to_owned(),
        ),
    ];

    for (command, error) in cases {
        assert_eq!(parse_command(&command).err(), Some(error), "{command}");
    }
}

/// Loose values are read as before: clamped, defaulted or dropped.
#[test]
fn loose_values_parse_as_before() {
    use super::{Command, parse_command};

    let container = |c: serde_json::Value| match parse_command(&c) {
        Ok(Command::ContainerAction(a)) => a,
        other => panic!("{other:?}"),
    };

    assert_eq!(container(json!({ "type": "container", "op": "logs", "tail": -1 })).tail, 0);
    assert_eq!(container(json!({ "type": "container", "op": "logs", "tail": "10" })).tail, 0);
    assert_eq!(container(json!({ "type": "container", "op": "logs", "tail": 99_999 })).tail, 5000);
    assert!(!container(json!({ "type": "container", "op": "inspect", "reveal_env": "true" })).reveal_env);
    assert!(!container(json!({ "type": "container", "op": "stats", "reveal_env": true })).reveal_env);
    assert_eq!(container(json!({ "type": "container", "op": "runtime", "ids": ["a", 5, "b"] })).ids, ["a", "b"]);

    let probe = |c: serde_json::Value| match parse_command(&c) {
        Ok(Command::NetProbe(p)) => p,
        other => panic!("{other:?}"),
    };

    assert_eq!(probe(json!({ "type": "probe", "targets": ["a", 1], "count": "3" })).count, 4);
    assert_eq!(probe(json!({ "type": "probe", "targets": ["a", 1], "count": 50 })).targets, ["a"]);
    assert_eq!(probe(json!({ "type": "probe", "targets": ["a"], "count": 50 })).count, 10);
    assert!(!probe(json!({ "type": "probe", "targets": ["a"], "tcp_only": "true" })).tcp_only);
    assert!(probe(json!({ "type": "probe", "targets": ["a:1"], "tcp_only": true })).tcp_only);
}

/// The answer wait: long for any `op: pull` or `action: apply`, whatever
/// the command type; the command's validity otherwise.
#[test]
fn wait_budgets_are_pinned() {
    use std::time::Duration;

    use super::wait_budget;

    let ttl = Duration::from_secs(120);
    let long = Duration::from_secs(20 * 60);
    assert_eq!(wait_budget(&json!({ "command": { "type": "container", "op": "pull" } }), ttl), long);
    assert_eq!(wait_budget(&json!({ "command": { "type": "site", "action": "apply" } }), ttl), long);
    assert_eq!(wait_budget(&json!({ "command": { "type": "ping", "action": "apply" } }), ttl), long);
    assert_eq!(wait_budget(&json!({ "command": { "type": "site", "action": "renew" } }), ttl), ttl);
    assert_eq!(wait_budget(&json!({ "command": { "type": "container", "op": "logs" } }), ttl), ttl);
    assert_eq!(wait_budget(&json!({}), ttl), ttl);
}
