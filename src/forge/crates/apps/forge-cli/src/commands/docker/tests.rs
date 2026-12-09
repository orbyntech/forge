//! Tests for the Docker request bodies.

use serde_json::json;

use super::inspect_body;

#[test]
fn inspect_bodies_keep_their_wire_form() {
    assert_eq!(
        inspect_body("web".into(), true).ok(),
        Some(json!({ "op": "inspect", "id": "web", "reveal_env": true }))
    );
    assert_eq!(
        inspect_body("web".into(), false).ok(),
        Some(json!({ "op": "inspect", "id": "web", "reveal_env": false }))
    );
}
