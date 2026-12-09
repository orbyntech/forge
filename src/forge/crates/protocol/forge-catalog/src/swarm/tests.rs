use std::collections::BTreeMap;

use super::*;

// A placeholder in the real token shape; never a real or published token.
const TOKEN: &str = "SWMTKN-1-placeholderhash0000000000000000000000000000-placeholdersecret00000";

#[test]
fn init_checks_address_port_and_pools() {
    let ok = SwarmOp::Init {
        advertise_addr: Some("192.0.2.10".into()),
        port: 2377,
        default_addr_pool: vec!["10.20.0.0/16".into()],
        autolock: false,
    };
    assert!(ok.validate().is_ok());
    let any = SwarmOp::Init {
        advertise_addr: Some("0.0.0.0".into()),
        port: 2377,
        default_addr_pool: vec![],
        autolock: false,
    };
    assert!(any.validate().is_err());
    let low = SwarmOp::Init {
        advertise_addr: Some("192.0.2.10".into()),
        port: 80,
        default_addr_pool: vec![],
        autolock: false,
    };
    assert!(low.validate().is_err());
    let pool = SwarmOp::Init {
        advertise_addr: Some("192.0.2.10".into()),
        port: 2377,
        default_addr_pool: vec!["10.0.0.0".into()],
        autolock: false,
    };
    assert!(pool.validate().is_err());
}

#[test]
fn join_needs_managers_and_a_real_token() {
    let join = |remote: &str, token: &str| SwarmOp::Join {
        remote_addrs: vec![remote.into()],
        join_token: token.into(),
        advertise_addr: Some("eth0".into()),
    };
    assert!(join("192.0.2.10:2377", TOKEN).validate().is_ok());
    assert!(join("192.0.2.10", TOKEN).validate().is_err(), "a port is required");
    assert!(join("192.0.2.10:2377", "letmein").validate().is_err());
    assert!(join("192.0.2.10:2377", "SWMTKN-1-a b").validate().is_err(), "no spaces or shell characters");
}

#[test]
fn node_updates_check_ids_and_labels() {
    let id = "24ifsmvkjbyhk7zxyo3wh9lkf".to_owned();
    let drain =
        SwarmOp::NodeUpdate { node_id: id.clone(), role: None, availability: Some(Availability::Drain), labels: None };
    assert!(drain.validate().is_ok());
    let nothing = SwarmOp::NodeUpdate { node_id: id.clone(), role: None, availability: None, labels: None };
    assert!(nothing.validate().is_err());
    let bad_id = SwarmOp::NodeRemove { node_id: "../x".into(), force: false };
    assert!(bad_id.validate().is_err());
    let labels = BTreeMap::from([("zone$".to_owned(), "a".to_owned())]);
    let bad = SwarmOp::NodeUpdate { node_id: id, role: None, availability: None, labels: Some(labels) };
    assert!(bad.validate().is_err());
}

#[test]
fn ops_round_trip_and_reject_unknown_fields() {
    let op = SwarmOp::RotateTokens { worker: true, manager: false };
    let json = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<SwarmOp>(&json).unwrap(), op);
    assert!(serde_json::from_str::<SwarmOp>(r#"{"op":"leave","force":true,"x":1}"#).is_err());
    assert!(
        SwarmOp::ServiceRemove { service_id: "01900000-0000-7000-8000-000000000001".into(), slot: "a".into() }
            .validate()
            .is_ok()
    );
    assert!(SwarmOp::ServiceRemove { service_id: "../x".into(), slot: String::new() }.validate().is_err());
}
