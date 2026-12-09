use serde_json::json;

use super::SetTags;

#[test]
fn tags_keep_their_wire_form() {
    let body = SetTags { tags: vec!["web".into(), "prod".into()] };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "tags": ["web", "prod"] })));
    assert_eq!(serde_json::from_value::<SetTags>(json!({ "tags": ["web", "prod"] })).ok(), Some(body));
    assert!(serde_json::from_value::<SetTags>(json!({})).is_err());
}
