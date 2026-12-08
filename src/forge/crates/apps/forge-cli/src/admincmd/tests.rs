use serde_json::json;

use crate::out::{self};

use super::*;

mod value_text_tests {
    use super::*;

    #[test]
    fn measures_render_as_numbers() {
        assert_eq!(
            value_text(&json!({"type": "measure", "state": {"milli": 85_250, "unit": "percent"}})),
            json!("85.3 %")
        );
        assert_eq!(
            value_text(&json!({"type": "measure", "state": {"milli": null, "unit": "percent"}})),
            json!("unknown")
        );
        assert_eq!(value_text(&json!({"type": "health", "state": "failing"})), json!("failing"));
    }
}

mod site_tests {
    use super::*;

    /// Issue #86: `sites get` output goes back into `sites update --file`.
    #[test]
    fn a_fetched_site_becomes_its_update_body() {
        let got = json!({
            "id": "s1", "name": "web",
            "config": {
                "spec": { "domains": ["app.example.test"], "kind": "proxy", "rules": [] },
                "placement": { "kind": "cluster", "cluster_id": "c1" },
                "edges": ["n1"], "cluster_id": "c1",
                "targets": [{ "kind": "external", "address": "192.0.2.5:8080" }],
                "standby_targets": [], "dns": null
            }
        });
        let want = json!({
            "name": "web", "domains": ["app.example.test"], "kind": "proxy", "rules": [],
            "placement": { "kind": "cluster", "cluster_id": "c1" },
            "targets": [{ "kind": "external", "address": "192.0.2.5:8080" }], "standby_targets": []
        });
        assert_eq!(site_spec(got.clone()), want);
        assert_eq!(site_spec(json!({ "result": got })), want, "a machine-format answer");
        assert_eq!(site_spec(want.clone()), want, "the update shape is kept");
    }
}

mod package_tests {
    use super::*;

    /// Issue #64: the lifecycle status has its own column next to the service state.
    #[test]
    fn installed_packages_show_status_and_state() {
        let rows = vec![json!({ "id": "i1", "package": "docker", "node": "lab-c", "version": "stable",
                                "status": "installed", "state": "running", "update_policy": "notify" })];
        let text = out::table(&rows, INSTALLED_COLS);
        let mut lines = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>());
        assert_eq!(lines.next(), Some(vec!["ID", "PACKAGE", "NODE", "VERSION", "STATUS", "STATE", "POLICY"]));
        assert_eq!(lines.next(), Some(vec!["i1", "docker", "lab-c", "stable", "installed", "running", "notify"]));
    }
}

mod body_tests {
    use serde_json::json;

    use super::super::access::user_body;
    use super::super::node_extra::{priority_body, signal_body};
    use super::super::packages::{action_body, policy_body, update_body};
    use super::super::settings::{email_test_body, public_address_body, setting_body, tenant_body};
    use super::super::system::apply_body;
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

    #[test]
    fn settings_bodies_keep_their_wire_form() {
        assert_eq!(setting_body("on".into()).ok(), Some(json!({ "value": "on" })));
        assert_eq!(
            public_address_body("https://forge.example.com".into()).ok(),
            Some(json!({ "value": "https://forge.example.com" }))
        );
        assert_eq!(email_test_body(Some("ops@example.com".into())).ok(), Some(json!({ "to": "ops@example.com" })));
        assert_eq!(email_test_body(None).ok(), Some(json!({ "to": null })));
        assert_eq!(tenant_body("acme".into()).ok(), Some(json!({ "name": "acme" })));
    }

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

    #[test]
    fn process_bodies_keep_their_wire_form() {
        assert_eq!(
            signal_body(1_700_000_000, "kill".into(), true).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "signal": "kill", "tree": true }))
        );
        assert_eq!(
            signal_body(1_700_000_000, "term".into(), false).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "signal": "term", "tree": false }))
        );
        assert_eq!(
            priority_body(1_700_000_000, Some(-5), None).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "nice": -5, "class": null }))
        );
        assert_eq!(
            priority_body(1_700_000_000, None, Some("high".into())).ok(),
            Some(json!({ "start_time": 1_700_000_000_u64, "nice": null, "class": "high" }))
        );
    }

    #[test]
    fn package_bodies_keep_their_wire_form() {
        assert_eq!(update_body("27.3.1-1".into()).ok(), Some(json!({ "build": "27.3.1-1" })));
        assert_eq!(policy_body("auto_patch".into()).ok(), Some(json!({ "update_policy": "auto_patch" })));
        assert_eq!(action_body("restart".into()).ok(), Some(json!({ "action": "restart" })));
    }
}
