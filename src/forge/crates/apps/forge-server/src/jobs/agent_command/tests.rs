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
