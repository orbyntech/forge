use forge_core::Timestamp;
use serde_json::json;

use super::ExtendBody;

#[test]
fn an_extension_sends_only_what_was_given() {
    let until = ExtendBody { ends_at: Some(Timestamp(1_795_140_000_000)), extend_secs: None };
    let by = ExtendBody { ends_at: None, extend_secs: Some(1800) };

    assert_eq!(serde_json::to_value(&until).ok(), Some(json!({ "ends_at": 1_795_140_000_000_i64 })));
    assert_eq!(serde_json::to_value(&by).ok(), Some(json!({ "extend_secs": 1800 })));
}

#[test]
fn an_extension_reads_missing_fields_as_none() {
    let body: Option<ExtendBody> = serde_json::from_value(json!({})).ok();

    assert_eq!(body, Some(ExtendBody::default()));
}

#[test]
fn an_extension_refuses_unknown_fields() {
    assert!(serde_json::from_value::<ExtendBody>(json!({ "extend_secs": 60, "until": 5 })).is_err());
}
