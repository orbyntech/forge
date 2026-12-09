//! Tests for the packages commands.

use serde_json::json;

use crate::out::{self};

use super::*;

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

    use super::super::{action_body, policy_body, update_body};

    #[test]
    fn package_bodies_keep_their_wire_form() {
        assert_eq!(update_body("27.3.1-1".into()).ok(), Some(json!({ "build": "27.3.1-1" })));
        assert_eq!(policy_body("auto_patch".into()).ok(), Some(json!({ "update_policy": "auto_patch" })));
        assert_eq!(action_body("restart".into()).ok(), Some(json!({ "action": "restart" })));
    }
}
