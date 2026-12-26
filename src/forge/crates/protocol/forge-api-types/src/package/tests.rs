use serde_json::json;

use super::{ActionRequest, PolicyRequest, UpdateRequest};

#[test]
fn package_bodies_keep_their_wire_form() {
    let update = UpdateRequest { build: "27.3.1-1".into(), accept_major: false };
    let policy = PolicyRequest { update_policy: "auto_patch".into() };
    let action = ActionRequest { action: "restart".into() };

    assert_eq!(serde_json::to_value(&update).ok(), Some(json!({ "build": "27.3.1-1" })));
    assert_eq!(serde_json::to_value(&policy).ok(), Some(json!({ "update_policy": "auto_patch" })));
    assert_eq!(serde_json::to_value(&action).ok(), Some(json!({ "action": "restart" })));
}

#[test]
fn package_bodies_need_their_field() {
    assert_eq!(
        serde_json::from_value::<ActionRequest>(json!({ "action": "stop" })).ok().map(|a| a.action),
        Some("stop".into())
    );
    assert!(serde_json::from_value::<UpdateRequest>(json!({})).is_err());
    assert!(serde_json::from_value::<PolicyRequest>(json!({})).is_err());
    assert!(serde_json::from_value::<ActionRequest>(json!({})).is_err());
}
