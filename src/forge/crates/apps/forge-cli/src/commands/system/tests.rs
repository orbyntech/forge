//! Tests for the system commands.

mod body_tests {
    use serde_json::json;

    use super::super::{agents_follow, apply_body, protected_nodes, then};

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
    fn a_script_chooses_before_agents_of_protected_environments_change() {
        let named = protected_nodes(&json!({ "protected_nodes": ["lab-a", "lab-b"] }));
        let follow = |chosen: Option<&str>, on: &[String], unattended| {
            agents_follow(chosen.map(str::to_owned), on, unattended).map_err(|e| e.to_string())
        };

        let refused = follow(None, &named, true).unwrap_err();
        assert!(refused.contains("lab-a, lab-b") && refused.contains("--agents none"), "{refused}");
        assert_eq!(follow(Some("rollout"), &named, true).as_deref(), Ok("rollout"));
        assert_eq!(follow(Some("none"), &named, true).as_deref(), Ok("none"));

        // At a terminal the question names them.
        assert_eq!(follow(None, &named, false).as_deref(), Ok("rollout"));
        assert!(then("rollout", &named).contains("lab-a, lab-b"));
        assert_eq!(then("none", &named), "");

        // An older server says nothing about it.
        assert_eq!(follow(None, &protected_nodes(&json!({})), true).as_deref(), Ok("rollout"));
    }
}
