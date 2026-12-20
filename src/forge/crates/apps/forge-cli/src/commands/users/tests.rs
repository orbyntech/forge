//! Tests for the users commands.

mod body_tests {
    use serde_json::json;

    use super::super::user_body;

    #[test]
    fn user_bodies_keep_their_wire_form() {
        assert_eq!(
            user_body("alice".into(), Some("alice@example.com".into()), "Alice".into(), "pw-123456".into()).ok(),
            Some(json!({
                "username": "alice", "email": "alice@example.com", "display_name": "Alice", "password": "pw-123456",
            }))
        );
        assert_eq!(
            user_body("bob".into(), None, String::new(), "pw-654321".into()).ok(),
            Some(json!({ "username": "bob", "email": null, "display_name": "", "password": "pw-654321" }))
        );
    }
}

mod change_tests {
    use serde_json::json;

    use super::super::disabled_body;

    #[test]
    fn disable_and_enable_send_only_the_flag() {
        assert_eq!(disabled_body(true).ok(), Some(json!({ "disabled": true })));
        assert_eq!(disabled_body(false).ok(), Some(json!({ "disabled": false })));
    }
}
