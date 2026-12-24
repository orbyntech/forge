//! Tests for the settings commands.

mod body_tests {
    use serde_json::json;

    use super::super::{email_test_body, public_address_body, setting_body, timezone_body};
    use crate::commands::tenants::tenant_body;

    #[test]
    fn settings_bodies_keep_their_wire_form() {
        assert_eq!(setting_body("on".into()).ok(), Some(json!({ "value": "on" })));
        assert_eq!(
            public_address_body("https://forge.example.com".into()).ok(),
            Some(json!({ "value": "https://forge.example.com" }))
        );
        assert_eq!(email_test_body(Some("ops@example.com".into())).ok(), Some(json!({ "to": "ops@example.com" })));
        assert_eq!(timezone_body("UTC".into()).ok(), Some(json!({ "name": "UTC" })));
        assert_eq!(email_test_body(None).ok(), Some(json!({ "to": null })));
        assert_eq!(tenant_body("acme".into()).ok(), Some(json!({ "name": "acme" })));
    }
}
