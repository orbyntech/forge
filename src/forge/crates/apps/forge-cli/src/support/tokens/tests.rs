//! Tests for the token bodies.

mod body_tests {
    use serde_json::json;

    use super::super::{TokenFlags, grant, token_body};

    #[test]
    fn token_bodies_keep_their_wire_form() {
        let plain = TokenFlags { never_expires: false, elevated: false };
        let both = TokenFlags { never_expires: true, elevated: true };
        let scope = "service:0190b6a2-7c3e-7a10-8f00-00000000d001";

        assert_eq!(
            token_body("ci".into(), None, plain, None).ok(),
            Some(json!({ "name": "ci", "expires_days": null, "never_expires": false }))
        );
        assert_eq!(
            token_body("ci".into(), Some(30), plain, None).ok(),
            Some(json!({ "name": "ci", "expires_days": 30, "never_expires": false }))
        );
        assert_eq!(
            token_body(
                "deploy".into(),
                None,
                both,
                serde_json::from_value(json!([{ "scope": scope, "actions": ["view", "deploy"] }])).ok(),
            )
            .ok(),
            Some(json!({
                "name": "deploy", "expires_days": null, "never_expires": true, "elevated": true,
                "restrictions": [{ "scope": scope, "actions": ["view", "deploy"] }],
            }))
        );
    }

    #[test]
    fn token_grants_keep_their_wire_form() {
        let scope = "environment:0190b6a2-7c3e-7a10-8f00-00000000d002";

        assert_eq!(
            serde_json::to_value(grant(scope.into(), " view, health.view ,")).ok(),
            Some(json!({ "scope": scope, "actions": ["view", "health.view"] }))
        );
        assert_eq!(serde_json::to_value(grant(scope.into(), "")).ok(), Some(json!({ "scope": scope, "actions": [] })));
    }
}
