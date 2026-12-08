//! Tests for the access profile, group and service account request bodies.

use serde_json::json;

use super::groups::group_body;
use super::profiles::{duplicate_body, profile_body, publish_body};
use super::service_accounts::{account_body, change_body};

#[test]
fn profile_bodies_keep_their_wire_form() {
    assert_eq!(
        profile_body("deployers".into(), "Ship releases".into(), vec!["view".into(), "deploy".into()]).ok(),
        Some(json!({ "name": "deployers", "description": "Ship releases", "actions": ["view", "deploy"] }))
    );
    assert_eq!(
        profile_body("readers".into(), String::new(), vec!["view".into()]).ok(),
        Some(json!({ "name": "readers", "description": "", "actions": ["view"] }))
    );
}

#[test]
fn publish_bodies_keep_their_wire_form() {
    let current = json!({ "id": "0190b6a2-7c3e-7a10-8f00-00000000c001", "name": "deployers", "revision": 3 });

    assert_eq!(
        publish_body(vec!["view".into(), "audit.read".into()], &current).ok(),
        Some(json!({ "actions": ["view", "audit.read"], "expected_revision": 3 }))
    );
}

#[test]
fn duplicate_and_group_bodies_keep_their_wire_form() {
    assert_eq!(duplicate_body("deployers-copy".into()).ok(), Some(json!({ "name": "deployers-copy" })));
    assert_eq!(
        group_body("oncall".into(), "Paged at night".into()).ok(),
        Some(json!({ "name": "oncall", "description": "Paged at night" }))
    );
    assert_eq!(group_body("ops".into(), String::new()).ok(), Some(json!({ "name": "ops", "description": "" })));
}

#[test]
fn service_account_bodies_keep_their_wire_form() {
    assert_eq!(
        account_body("ci".into(), "Builds".into(), Some("alice".into())).ok(),
        Some(json!({ "name": "ci", "description": "Builds", "owner": "alice" }))
    );
    assert_eq!(
        account_body("ci".into(), String::new(), None).ok(),
        Some(json!({ "name": "ci", "description": "", "owner": null }))
    );
    assert_eq!(change_body(true).ok(), Some(json!({ "disabled": true })));
    assert_eq!(change_body(false).ok(), Some(json!({ "disabled": false })));
}
