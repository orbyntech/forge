use serde_json::json;

use super::{NewKey, NewTokenGrant};

fn key(name: &str) -> NewKey {
    NewKey { name: name.into(), expires_days: None, never_expires: false, elevated: false, restrictions: None }
}

#[test]
fn a_key_sends_elevated_and_restrictions_only_when_set() {
    let grant = NewTokenGrant { scope: "service:x".into(), actions: vec!["view".into()] };
    let full = NewKey {
        expires_days: Some(30),
        never_expires: true,
        elevated: true,
        restrictions: Some(vec![grant]),
        ..key("deploy")
    };

    assert_eq!(
        serde_json::to_value(key("ci")).ok(),
        Some(json!({ "name": "ci", "expires_days": null, "never_expires": false }))
    );
    assert_eq!(
        serde_json::to_value(&full).ok(),
        Some(json!({
            "name": "deploy", "expires_days": 30, "never_expires": true, "elevated": true,
            "restrictions": [{ "scope": "service:x", "actions": ["view"] }],
        }))
    );
}

#[test]
fn a_key_reads_missing_fields_as_defaults() {
    let k: Option<NewKey> = serde_json::from_value(json!({ "name": "ci" })).ok();

    assert_eq!(k, Some(key("ci")));
}

#[test]
fn a_key_refuses_unknown_fields() {
    assert!(serde_json::from_value::<NewKey>(json!({ "name": "ci", "restriction": [] })).is_err());
    assert!(serde_json::from_value::<NewTokenGrant>(json!({ "scope": "x", "actions": [], "id": 1 })).is_err());
}
