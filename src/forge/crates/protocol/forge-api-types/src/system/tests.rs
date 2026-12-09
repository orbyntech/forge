use serde_json::json;

use super::ApplyRequest;

#[test]
fn an_update_sends_every_field() {
    let r = ApplyRequest { version: "1.2.0".into(), agents: Some("none".into()), batch: Some(5) };

    assert_eq!(serde_json::to_value(&r).ok(), Some(json!({ "version": "1.2.0", "agents": "none", "batch": 5 })));
}

#[test]
fn an_update_needs_only_a_version() {
    let r = serde_json::from_value::<ApplyRequest>(json!({ "version": "1.2.0" })).ok();

    assert_eq!(r, Some(ApplyRequest { version: "1.2.0".into(), agents: None, batch: None }));
    assert!(serde_json::from_value::<ApplyRequest>(json!({ "version": "1.2.0", "to": "x" })).is_err());
}
