use serde_json::json;

use super::{RenameRequest, RevokeRequest};

#[test]
fn a_rename_keeps_its_wire_form() {
    let body = RenameRequest { name: "Web 1".into() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "name": "Web 1" })));
    assert_eq!(
        serde_json::from_value::<RenameRequest>(json!({ "name": "" })).ok(),
        Some(RenameRequest { name: "".into() })
    );
    assert!(serde_json::from_value::<RenameRequest>(json!({})).is_err());
}

#[test]
fn a_revoke_sends_the_hostname_and_the_code() {
    let with = RevokeRequest { confirm_hostname: "lab-a".into(), totp_code: Some("123456".into()) };
    let without = RevokeRequest { confirm_hostname: "lab-a".into(), totp_code: None };

    assert_eq!(serde_json::to_value(&with).ok(), Some(json!({ "confirm_hostname": "lab-a", "totp_code": "123456" })));
    assert_eq!(serde_json::to_value(&without).ok(), Some(json!({ "confirm_hostname": "lab-a", "totp_code": null })));
}

#[test]
fn a_revoke_reads_missing_fields_as_empty() {
    let body: Option<RevokeRequest> = serde_json::from_value(json!({})).ok();

    assert!(body.is_some_and(|b| b.confirm_hostname.is_empty() && b.totp_code.is_none()));
    assert!(serde_json::from_value::<RevokeRequest>(json!({ "hostname": "lab-a" })).is_err());
}
