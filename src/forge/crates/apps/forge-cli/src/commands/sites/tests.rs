//! Tests for the sites commands.

use serde_json::json;

use super::*;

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
