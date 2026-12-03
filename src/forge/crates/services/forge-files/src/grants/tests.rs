use std::net::IpAddr;

use forge_core::files::{FileGrant, NEVER_EXPIRES};
use forge_core::{ServerId, Timestamp};
use serde_json::json;

use super::policy::valid_ip_entry;
use super::*;

fn grant() -> FileGrant {
    FileGrant {
        id: "fg0000000000000001".into(),
        workspace_id: forge_core::WorkspaceId::new(),
        server_id: ServerId::new(),
        name: "vendor".into(),
        roots: vec!["fr_a".into(), "fr_b".into()],
        write: true,
        delete: false,
        token_hash: "secret-hash".into(),
        created_by: "user:x".into(),
        owner: "user:x".into(),
        created_at: Timestamp(0),
        expires_at: Timestamp(1_000),
        revoked_at: None,
        allowed_ips: vec![],
        max_sessions: 2,
        bandwidth_kbps: None,
        transfer_limit: Some(100),
        bytes_transferred: 5,
        last_used_at: None,
    }
}

#[test]
fn diffs_show_before_and_after_without_secrets() {
    let a = grant();
    let mut b = a.clone();
    b.name = "renamed".into();
    b.token_hash = "other".into();
    b.bytes_transferred = 99;
    let d = grant_diff(&a, &b);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d["name"], json!({"before": "vendor", "after": "renamed"}));
    assert!(!serde_json::to_string(&d).unwrap_or_default().contains("hash"));
}

#[test]
fn narrowing_is_detected_and_widening_is_not() {
    let a = grant();
    let widen = |f: &dyn Fn(&mut FileGrant)| {
        let mut b = a.clone();
        f(&mut b);
        narrows(&a, &b)
    };
    assert!(!widen(&|b| b.name = "x".into()));
    assert!(!widen(&|b| b.delete = true));
    assert!(!widen(&|b| b.roots.push("fr_c".into())));
    assert!(!widen(&|b| b.transfer_limit = None));
    assert!(!widen(&|b| b.expires_at = Timestamp(NEVER_EXPIRES)));
    assert!(!widen(&|b| b.max_sessions = 5));
    assert!(widen(&|b| b.write = false));
    assert!(widen(&|b| b.roots = vec!["fr_a".into()]));
    assert!(widen(&|b| b.allowed_ips = vec!["10.0.0.0/8".into()]));
    assert!(widen(&|b| b.bandwidth_kbps = Some(10)));
    assert!(widen(&|b| b.transfer_limit = Some(50)));
    assert!(widen(&|b| b.max_sessions = 1));
    assert!(widen(&|b| b.expires_at = Timestamp(500)));
}

#[test]
fn widening_means_new_folders_or_operations() {
    let a = grant();
    let mut b = a.clone();
    b.write = false;
    b.roots.pop();
    assert!(!widens(&a, &b), "narrowing keeps the owner");
    b.delete = true;
    assert!(widens(&a, &b));
    let mut c = a.clone();
    c.roots = vec!["fr_c".into()];
    assert!(widens(&a, &c));
    let mut d = a.clone();
    d.name = "x".into();
    d.expires_at = Timestamp(NEVER_EXPIRES);
    assert!(!widens(&a, &d), "expiry and restrictions do not move ownership");
}

#[test]
fn changes_tell_null_from_absent() {
    let c: GrantChanges = serde_json::from_value(json!({"bandwidth_kbps": null})).unwrap_or_default();
    assert_eq!(c.bandwidth_kbps, Some(None));
    assert_eq!(c.transfer_limit, None);
    assert!(serde_json::from_value::<GrantChanges>(json!({"token_hash": "x"})).is_err());
}

#[test]
fn ip_allowlists() {
    let ip = |s: &str| s.parse::<IpAddr>().ok();
    assert!(ip_allowed(&[], ip("203.0.113.9")));
    let list = vec!["203.0.113.0/24".to_owned(), "2001:db8::/32".to_owned(), "198.51.100.7".to_owned()];
    assert!(ip_allowed(&list, ip("203.0.113.9")));
    assert!(!ip_allowed(&list, ip("203.0.114.9")));
    assert!(ip_allowed(&list, ip("2001:db8::1")));
    assert!(ip_allowed(&list, ip("198.51.100.7")));
    assert!(!ip_allowed(&list, ip("198.51.100.8")));
    assert!(!ip_allowed(&list, None));
    assert!(
        valid_ip_entry("10.0.0.0/8") && valid_ip_entry("::1") && !valid_ip_entry("10.0.0.0/33") && !valid_ip_entry("x")
    );
}
