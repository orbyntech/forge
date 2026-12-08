use serde_json::json;

use super::{Change, NewServiceAccount};

#[test]
fn a_new_service_account_sends_a_missing_owner_as_null() {
    let a = NewServiceAccount { name: "ci".into(), description: String::new(), owner: None };

    assert_eq!(serde_json::to_value(&a).ok(), Some(json!({ "name": "ci", "description": "", "owner": null })));
    assert_eq!(serde_json::to_value(Change { disabled: Some(true) }).ok(), Some(json!({ "disabled": true })));
}

#[test]
fn service_account_bodies_read_missing_fields_as_defaults() {
    let a: Option<NewServiceAccount> = serde_json::from_value(json!({ "name": "ci" })).ok();
    let c: Option<Change> = serde_json::from_value(json!({})).ok();

    assert_eq!(a, Some(NewServiceAccount { name: "ci".into(), description: String::new(), owner: None }));
    assert_eq!(c, Some(Change::default()));
    assert!(serde_json::from_value::<Change>(json!({ "enabled": true })).is_err());
}
