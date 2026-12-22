//! Tests for the access role names, how users are named, and the profile,
//! group and role-binding request bodies.

use serde_json::json;

use super::groups::{effective_path, group_body};
use super::profiles::{duplicate_body, profile_body, publish_body};
use super::run::{grant_body, role_id};
use super::user_key;

#[test]
fn viewer_is_sent_as_its_stored_id() {
    assert_eq!(role_id("viewer"), "customer");
    assert_eq!(role_id(" customer "), "customer");
    assert_eq!(role_id("operator"), "operator");
    assert_eq!(role_id("nobody"), "nobody");
}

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

const ID: &str = "0190b6a2-7c3e-7a10-8f00-00000000c001";

#[test]
fn users_are_named_by_id_or_by_login() {
    assert_eq!(user_key(ID), "user_id");
    assert_eq!(user_key("alice"), "login");
    assert_eq!(user_key("alice@example.com"), "login");
}

#[test]
fn grant_names_the_user_without_listing_accounts() {
    assert_eq!(
        grant_body("alice", "operator", "workspace:w1").ok(),
        Some(json!({ "login": "alice", "role": "operator", "scope": "workspace:w1" }))
    );
    assert_eq!(
        grant_body(ID, "customer", "cluster:c1").ok(),
        Some(json!({ "user_id": ID, "role": "customer", "scope": "cluster:c1" }))
    );
}

#[test]
fn effective_access_names_the_user_in_the_query() {
    assert_eq!(
        effective_path("bob@example.com", "workspace:w1"),
        "/api/v1/access/effective?login=bob%40example.com&scope=workspace%3Aw1"
    );
    assert_eq!(effective_path(ID, "service:s1"), format!("/api/v1/access/effective?user_id={ID}&scope=service%3As1"));
}
