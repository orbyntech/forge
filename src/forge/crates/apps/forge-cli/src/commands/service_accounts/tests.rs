//! Tests for the service account request bodies.

use serde_json::json;

use super::{account_body, change_body};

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
