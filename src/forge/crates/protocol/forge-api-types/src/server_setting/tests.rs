use serde_json::json;

use super::{PublicAddressRequest, SystemEmailTest};

#[test]
fn server_setting_bodies_serialize_every_field() {
    let a = PublicAddressRequest { value: "https://forge.example.com".into() };

    assert_eq!(serde_json::to_value(&a).ok(), Some(json!({ "value": "https://forge.example.com" })));
    assert_eq!(serde_json::to_value(SystemEmailTest::default()).ok(), Some(json!({ "to": null })));
}

#[test]
fn a_test_email_reads_a_missing_recipient_as_none() {
    assert_eq!(serde_json::from_value::<SystemEmailTest>(json!({})).ok(), Some(SystemEmailTest::default()));
    assert!(serde_json::from_value::<SystemEmailTest>(json!({ "to": "a@example.com", "cc": "b" })).is_err());
    assert!(serde_json::from_value::<PublicAddressRequest>(json!({ "value": "x", "path": "/" })).is_err());
}
