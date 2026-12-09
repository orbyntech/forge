//! Tests for the system commands.

mod body_tests {
    use serde_json::json;

    use super::super::apply_body;

    #[test]
    fn apply_bodies_keep_their_wire_form() {
        assert_eq!(
            apply_body("1.2.0".into(), "rollout".into(), 1).ok(),
            Some(json!({ "version": "1.2.0", "agents": "rollout", "batch": 1 }))
        );
        assert_eq!(
            apply_body("1.3.0-rc-01".into(), "none".into(), 5).ok(),
            Some(json!({ "version": "1.3.0-rc-01", "agents": "none", "batch": 5 }))
        );
    }
}
