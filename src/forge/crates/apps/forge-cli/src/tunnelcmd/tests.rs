use std::net::{IpAddr, SocketAddr};

use serde_json::json;

use super::*;

#[test]
fn sizes_read_well() {
    assert_eq!(size(512), "512 B");
    assert_eq!(size(12_300_000), "12.3 MB");
}

#[test]
fn lifetimes_parse() {
    assert_eq!(parse_lifetime("30m").ok(), Some(Some(30)));
    assert_eq!(parse_lifetime("8h").ok(), Some(Some(480)));
    assert_eq!(parse_lifetime("3d").ok(), Some(Some(3 * 24 * 60)));
    assert_eq!(parse_lifetime("1h30m").ok(), Some(Some(90)));
    assert_eq!(parse_lifetime("never").ok(), Some(None));
    assert!(parse_lifetime("8").is_err());
    assert!(parse_lifetime("0h").is_err());
    assert!(parse_lifetime("soon").is_err());
}

#[test]
fn expiry_reads_like_a_person_says_it() {
    assert_eq!(expires_in(8 * 3_600_000), "8 h");
    assert_eq!(expires_in(29 * 60_000), "29 min");
    assert_eq!(expires_in(3 * 24 * 3_600_000), "3 d");
    assert_eq!(expiry_text(&json!({ "expires_at": null })), "never expires");
}

#[test]
fn keys_split_and_match_services() {
    assert_eq!(split_key("app:site@lab-b:8080"), Some(("app", "site", "lab-b", "8080")));
    assert_eq!(split_key("stack:seq-b/seq@lab-c:80"), Some(("stack", "seq-b/seq", "lab-c", "80")));
    assert_eq!(split_key("nonsense"), None);
    let e = json!({ "kind": "stack", "name": "seq", "label": "seq-b/seq" });
    assert!(matches_service(&e, "seq", Some("seq-b")));
    assert!(!matches_service(&e, "seq", Some("other")));
    assert!(matches_service(&json!({ "name": "Site" }), "site", None));
}

#[test]
fn local_side_is_a_url_only_for_http() {
    let a: SocketAddr = "127.0.0.1:18080".parse().unwrap_or(SocketAddr::new(IpAddr::from([127, 0, 0, 1]), 1));
    assert_eq!(local_text(Some("http"), a), "http://127.0.0.1:18080");
    assert_eq!(local_text(Some("ingest"), a), "127.0.0.1:18080");
    assert_eq!(local_text(None, a), "127.0.0.1:18080");
}

#[test]
fn database_hints_follow_the_engine() {
    let r = Resolved {
        kind: "package".into(),
        reference: "orders-pg".into(),
        label: "orders-pg (web)".into(),
        key_target: "orders-pg".into(),
        node_id: Some("n1".into()),
        node_name: "lab-c".into(),
        nodes: vec!["lab-c".into()],
        ports: vec![PortChoice { port: 5432, role: Some("postgres".into()) }],
        chosen: vec![5432],
    };
    let a: SocketAddr = "127.0.0.1:15432".parse().unwrap_or(SocketAddr::new(IpAddr::from([127, 0, 0, 1]), 1));
    assert_eq!(db_hint(&r, 5432, a).as_deref(), Some("psql -h 127.0.0.1 -p 15432 -U postgres"));
    let mut other = r.clone();
    other.reference = "cache".into();
    other.label = "cache".into();
    other.ports = vec![PortChoice { port: 9999, role: Some("custom".into()) }];
    assert_eq!(db_hint(&other, 9999, a), None);
}

#[test]
fn target_body_carries_node_and_ports() {
    let r = Resolved {
        kind: "app".into(),
        reference: "site".into(),
        label: "site (web)".into(),
        key_target: "site".into(),
        node_id: Some("n1".into()),
        node_name: "lab-b".into(),
        nodes: vec!["lab-b".into()],
        ports: vec![PortChoice { port: 8080, role: Some("http".into()) }],
        chosen: vec![8080],
    };
    assert_eq!(target_body(&r, &[8080]), json!({ "kind": "app", "ref": "site", "server_id": "n1", "ports": [8080] }));
    let mut any = r;
    any.node_id = None;
    assert_eq!(target_body(&any, &[]), json!({ "kind": "app", "ref": "site" }));
}
