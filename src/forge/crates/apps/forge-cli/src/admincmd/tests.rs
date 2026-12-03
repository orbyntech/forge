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
