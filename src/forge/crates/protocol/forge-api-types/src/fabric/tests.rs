use serde_json::json;

use super::SuggestInput;

#[test]
fn a_suggestion_sends_the_name_only_when_given() {
    let plain = SuggestInput { prefix: 24, name: None };
    let named = SuggestInput { prefix: 16, name: Some("lab".into()) };

    assert_eq!(serde_json::to_value(&plain).ok(), Some(json!({ "prefix": 24 })));
    assert_eq!(serde_json::to_value(&named).ok(), Some(json!({ "prefix": 16, "name": "lab" })));
}

#[test]
fn a_suggestion_reads_a_missing_prefix_as_16() {
    let body = serde_json::from_value::<SuggestInput>(json!({})).ok();

    assert_eq!(body, Some(SuggestInput { prefix: 16, name: None }));
}
