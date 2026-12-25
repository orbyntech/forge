use forge_catalog::SiteSpec;
use forge_catalog::fabric::FabricOp;
use forge_catalog::ingress::IngressOp;
use forge_core::Action;
use serde_json::json;

use super::{NodeCommand, SiteCommand};
use crate::jobs::agent_command::{parse_command, required_action};

fn spec() -> SiteSpec {
    serde_json::from_value(json!({ "name": "web", "domains": ["example.com"] })).unwrap()
}

/// Every variant serialises to the JSON its call site built with `json!`
/// before the type existed, so stored jobs and new ones look the same.
#[test]
fn commands_serialise_as_the_json_they_replace() {
    let spec = spec();
    let ingress = IngressOp::Status { vips: vec!["192.0.2.10".into()] };
    let cases = [
        (NodeCommand::CollectFacts, json!({ "type": "collect_facts" })),
        (
            NodeCommand::Container {
                op: "logs".into(),
                id: "web".into(),
                image: String::new(),
                tail: 20,
                since: "10".into(),
                reveal_env: false,
                ids: vec!["a".into()],
            },
            json!({
                "type": "container", "op": "logs", "id": "web", "image": "", "tail": 20, "since": "10",
                "reveal_env": false, "ids": ["a"],
            }),
        ),
        (
            NodeCommand::Probe { targets: vec!["192.0.2.2".into()], count: 4, tcp_only: false },
            json!({ "type": "probe", "targets": ["192.0.2.2"], "count": 4 }),
        ),
        (NodeCommand::Dns { op: json!({ "op": "zones" }) }, json!({ "type": "dns", "op": { "op": "zones" } })),
        (
            NodeCommand::Fabric { op: FabricOp::Remove { iface: "forge0".into() } },
            json!({ "type": "fabric", "op": { "op": "remove", "iface": "forge0" } }),
        ),
        (
            NodeCommand::Ingress { op: ingress.clone() },
            json!({ "type": "ingress", "op": serde_json::to_value(&ingress).unwrap() }),
        ),
        (
            NodeCommand::Ingress { op: IngressOp::Remove },
            json!({ "type": "ingress", "op": serde_json::to_value(IngressOp::Remove).unwrap() }),
        ),
    ];

    for (command, expected) in cases {
        assert_eq!(command.to_value().unwrap(), expected, "{command:?}");
    }

    for (action, name) in [
        (SiteCommand::Apply, "apply"),
        (SiteCommand::Remove, "remove"),
        (SiteCommand::Status, "status"),
        (SiteCommand::Renew, "renew"),
        (SiteCommand::ClearCache, "clear_cache"),
        (SiteCommand::AccessLog, "access_log"),
        (SiteCommand::ErrorLog, "error_log"),
    ] {
        let command = NodeCommand::Site { action, spec: Box::new(spec.clone()) };
        assert_eq!(command.to_value().unwrap(), json!({ "type": "site", "action": name, "spec": spec }));
        assert_eq!(action.as_str(), name);
    }
}

/// Each variant, as built, parses into a wire command and needs an explicit
/// action, never the fail-closed default by accident.
#[test]
fn every_command_parses_and_has_its_action() {
    let action = |c: &NodeCommand| required_action(&json!({ "command": c.to_value().unwrap() }));
    let site = |a| NodeCommand::Site { action: a, spec: Box::new(spec()) };
    let cases = [
        (NodeCommand::CollectFacts, Action::ServerManage),
        (
            NodeCommand::Container {
                op: "stats".into(),
                id: "web".into(),
                image: String::new(),
                tail: 0,
                since: String::new(),
                reveal_env: false,
                ids: Vec::new(),
            },
            Action::ServerManage,
        ),
        (NodeCommand::Probe { targets: vec!["192.0.2.2".into()], count: 4, tcp_only: true }, Action::ServerManage),
        (NodeCommand::Dns { op: json!({ "op": "zones" }) }, Action::ServerManage),
        (NodeCommand::Dns { op: json!({ "op": "set_records" }) }, Action::ProxyManage),
        (NodeCommand::Fabric { op: FabricOp::Remove { iface: "forge0".into() } }, Action::ServerCommand),
        (NodeCommand::Ingress { op: IngressOp::Status { vips: Vec::new() } }, Action::ServerManage),
        (NodeCommand::Ingress { op: IngressOp::Remove }, Action::ProxyManage),
        (site(SiteCommand::Apply), Action::ProxyManage),
        (site(SiteCommand::Remove), Action::ProxyManage),
        (site(SiteCommand::Status), Action::ServerManage),
        (site(SiteCommand::Renew), Action::ProxyManage),
        (site(SiteCommand::ClearCache), Action::ProxyManage),
        (site(SiteCommand::AccessLog), Action::ServerManage),
        (site(SiteCommand::ErrorLog), Action::ServerManage),
    ];

    for (command, expected) in cases {
        assert_eq!(action(&command), expected, "{command:?}");
    }

    // The ones that need no further fields also parse.
    for command in [NodeCommand::CollectFacts, NodeCommand::Dns { op: json!({ "op": "zones" }) }] {
        assert!(parse_command(&command.to_value().unwrap()).is_ok(), "{command:?}");
    }
}
