//! Tests for the DNS request bodies.

use serde_json::json;

use super::suffix_body;

#[test]
fn suffix_bodies_keep_their_wire_form() {
    assert_eq!(suffix_body("home.arpa".into()).ok(), Some(json!({ "suffix": "home.arpa" })));
    assert_eq!(suffix_body(String::new()).ok(), Some(json!({ "suffix": "" })));
}
