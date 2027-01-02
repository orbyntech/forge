//! Tests for the node commands.

use serde_json::{Value, json};

use super::*;

/// F-01: `nodes list --cluster lab` resolves the cluster name to its id
/// before filtering on `cluster_id` (comparing the name matched nothing).
#[test]
fn cluster_filter_takes_a_name() {
    let clusters = json!([
        { "id": "c-lab", "name": "lab", "abbr": "LB" },
        { "id": "c-prod", "name": "prod", "abbr": "PR" },
    ]);
    let mut nodes = vec![
        json!({ "hostname": "lab-a", "cluster_id": "c-lab" }),
        json!({ "hostname": "lab-b", "cluster_id": "c-lab" }),
        json!({ "hostname": "web-1", "cluster_id": "c-prod" }),
        json!({ "hostname": "loose", "cluster_id": null }),
    ];

    for needle in ["lab", "LAB", "lb", "c-lab"] {
        let id = crate::support::lookup::pick(&clusters, &["name", "abbr"], "cluster", needle).map(|c| c["id"].clone());
        assert_eq!(id.ok(), Some(json!("c-lab")), "{needle}");
    }

    assert!(crate::support::lookup::pick(&clusters, &["name", "abbr"], "cluster", "nope").is_err());
    filter_cluster(&mut nodes, "c-lab");
    let names: Vec<&str> = nodes.iter().filter_map(|n| n["hostname"].as_str()).collect();
    assert_eq!(names, ["lab-a", "lab-b"]);
}

#[test]
fn command_results_are_readable() {
    assert_eq!(command_result("ping", &Value::Null), json!("ping: done (no output)"));
    assert_eq!(command_result("x", &json!("active\n")), json!("active"));
    assert_eq!(command_result("x", &json!("{\"active\":true}")), json!({ "active": true }));
}

mod body_tests {
    use serde_json::json;

    use super::super::node_extra::{priority_body, signal_body};
    use super::super::run::{dns_name_body, rename_body, renamed_note, revoke_body, tags_body};

    #[test]
    fn node_bodies_keep_their_wire_form() {
        assert_eq!(tags_body(vec!["web".into(), "prod".into()]).ok(), Some(json!({ "tags": ["web", "prod"] })));
        assert_eq!(tags_body(Vec::new()).ok(), Some(json!({ "tags": [] })));
        assert_eq!(rename_body("Web 1".into()).ok(), Some(json!({ "name": "Web 1" })));
        assert_eq!(rename_body(String::new()).ok(), Some(json!({ "name": "" })));
        assert_eq!(dns_name_body("web-1".into()).ok(), Some(json!({ "label": "web-1" })));
        assert_eq!(dns_name_body(String::new()).ok(), Some(json!({ "label": "" })));
    }

    #[test]
    fn a_renamed_machine_is_noted() {
        let note = renamed_note(&json!({ "hostname": "lab-a", "reported_hostname": "lab-z" })).unwrap();
        assert!(note.contains("lab-z") && note.ends_with("accept-hostname lab-a`"), "{note}");
        assert_eq!(renamed_note(&json!({ "hostname": "lab-a" })), None);
    }

    #[test]
    fn revoke_bodies_keep_their_wire_form() {
        assert_eq!(
            revoke_body("lab-a".into(), Some("123456".into())).ok(),
            Some(json!({ "confirm_hostname": "lab-a", "totp_code": "123456" }))
        );
        assert_eq!(
            revoke_body("lab-a".into(), None).ok(),
            Some(json!({ "confirm_hostname": "lab-a", "totp_code": null }))
        );
    }

    #[test]
    fn process_bodies_keep_their_wire_form() {
        assert_eq!(
            signal_body(1_700_000_000, "kill".into(), true).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "signal": "kill", "tree": true }))
        );
        assert_eq!(
            signal_body(1_700_000_000, "term".into(), false).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "signal": "term", "tree": false }))
        );
        assert_eq!(
            priority_body(1_700_000_000, Some(-5), None).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "nice": -5, "class": null }))
        );
        assert_eq!(
            priority_body(1_700_000_000, None, Some("high".into())).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "nice": null, "class": "high" }))
        );
    }
}

mod value_text_tests {
    use super::*;

    #[test]
    fn measures_render_as_numbers() {
        assert_eq!(
            value_text(&json!({"type": "measure", "state": {"milli": 85_250, "unit": "percent"}})),
            json!("85.3 %")
        );
        assert_eq!(
            value_text(&json!({"type": "measure", "state": {"milli": null, "unit": "percent"}})),
            json!("unknown")
        );
        assert_eq!(value_text(&json!({"type": "health", "state": "failing"})), json!("failing"));
    }
}

#[test]
fn fleet_links_name_their_nodes() {
    let v = json!({ "links": [
        { "from": "n1", "to": "n2", "ok": true, "latency_ms": 0.42, "checked_at": 1_765_000_000_000_i64 },
        { "from": "n2", "to": "n9", "ok": false, "latency_ms": null, "checked_at": 1_765_000_000_000_i64 },
    ] });
    let names: std::collections::HashMap<String, String> =
        [("n1".to_owned(), "lab-a".to_owned()), ("n2".to_owned(), "lab-b".to_owned())].into();
    let Ok(rows) = super::connectivity::link_rows(&v, &names) else { panic!("rows") };

    assert_eq!((rows[0]["from"].clone(), rows[0]["to"].clone()), (json!("lab-a"), json!("lab-b")));
    assert_eq!(rows[1]["to"], "n9", "an unknown node keeps its id");
}

#[test]
fn connectivity_takes_a_node_or_a_cluster() {
    use clap::Parser;

    assert!(crate::Cli::try_parse_from(["forge", "nodes", "connectivity", "--cluster", "lab"]).is_ok());
    assert!(crate::Cli::try_parse_from(["forge", "nodes", "connectivity", "lab-b", "--probe"]).is_ok());
    assert!(crate::Cli::try_parse_from(["forge", "nodes", "connectivity", "--probe"]).is_err());
    assert!(crate::Cli::try_parse_from(["forge", "nodes", "connectivity", "lab-b", "--cluster", "lab"]).is_err());
}

#[test]
fn a_rule_is_built_from_flags() {
    use clap::Parser;

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        cmd: ExecRulesCmd,
    }

    let parse = |words: &[&str]| Cli::try_parse_from(["x", "add", "Restarts"].iter().chain(words));

    let body = |words: &[&str]| match parse(words).map(|c| c.cmd) {
        Ok(ExecRulesCmd::Add(a)) => rule_body(*a, "workspace:w1".into()).unwrap(),
        _ => Value::Null,
    };

    let v = body(&["--result", "approve", "--program", "systemctl", "--arguments", "^stop ", "--protected"]);
    assert_eq!(v["matches"], json!({"kind": "program", "names": ["systemctl"], "arguments": "^stop "}));
    assert_eq!((&v["protected_only"], &v["enabled"]), (&json!(true), &json!(true)));

    let v = body(&["--result", "block", "--any", "--hours", "18:00-08:00", "--zone", "UTC", "--days", "sat-sun"]);
    assert_eq!((&v["matches"]["kind"], &v["hours"]["days"]), (&json!("any"), &json!(["sat", "sun"])));

    assert!(parse(&["--result", "block"]).is_err(), "it must match something");
    assert!(parse(&["--result", "block", "--any", "--shells"]).is_err(), "and only one thing");
}
