//! Tests for the cluster network command.

use std::collections::BTreeMap;

use forge_catalog::fabric::{FabricMode, FabricSpec};

use super::fetch::suggest_body;
use super::spec::{SetArgs, merged_spec, parse_endpoint};
use super::views::Suggestion;

fn args() -> SetArgs {
    SetArgs { subnet: None, domain: None, port: None, endpoints: None }
}

#[test]
fn endpoints_parse_as_node_host_port() {
    assert_eq!(parse_endpoint("lab-b=192.0.2.10:51820").unwrap(), ("lab-b".into(), "192.0.2.10:51820".into()));
    assert_eq!(parse_endpoint("lab-c=edge.example:4000").unwrap().1, "edge.example:4000");
    assert!(parse_endpoint("lab-b").is_err());
    assert!(parse_endpoint("lab-b=192.0.2.10").is_err());
    assert!(parse_endpoint("lab-b=192.0.2.10:0").is_err());
    assert!(parse_endpoint("=192.0.2.10:1").is_err());
}

#[test]
fn a_new_network_takes_the_suggestion_and_flags_win() {
    let s = Suggestion { subnet: "10.64.0.0/16".into(), domain: "lab.forge.internal".into() };
    let spec = merged_spec(None, args(), Some(&s)).unwrap();
    assert_eq!(
        (spec.subnet.to_string(), spec.domain.as_str(), spec.port),
        ("10.64.0.0/16".into(), "lab.forge.internal", 51820)
    );

    let mut a = args();
    a.subnet = Some("10.80.0.0/20".parse().unwrap());
    a.port = Some(51900);
    let spec = merged_spec(None, a, Some(&s)).unwrap();
    assert_eq!((spec.subnet.to_string(), spec.port), ("10.80.0.0/20".into(), 51900));

    assert!(merged_spec(None, args(), None).is_err(), "nothing to start from");
}

#[test]
fn a_saved_network_keeps_what_the_flags_leave_out() {
    let saved = FabricSpec {
        subnet: "10.64.0.0/16".parse().unwrap(),
        mode: FabricMode::Mesh,
        domain: "lab.forge.internal".into(),
        port: 51821,
        endpoints: BTreeMap::from([("n1".into(), "192.0.2.1:51821".into())]),
    };
    let mut a = args();
    a.domain = Some("prod.forge.internal".into());
    let spec = merged_spec(Some(saved.clone()), a, None).unwrap();
    assert_eq!((spec.domain.as_str(), spec.port, spec.endpoints.len()), ("prod.forge.internal", 51821, 1));

    let mut a = args();
    a.subnet = Some("8.8.0.0/16".parse().unwrap());
    assert!(merged_spec(Some(saved), a, None).is_err(), "a public subnet is refused before sending");
}

#[test]
fn suggest_bodies_keep_their_wire_form() {
    assert_eq!(suggest_body(16).ok(), Some(serde_json::json!({ "prefix": 16 })));
    assert_eq!(suggest_body(24).ok(), Some(serde_json::json!({ "prefix": 24 })));
}
