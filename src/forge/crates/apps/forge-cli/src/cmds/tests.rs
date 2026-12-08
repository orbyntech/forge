//! Tests for the command groups.

use serde_json::{Value, json};

use super::*;

/// F-01: `nodes list --cluster lab` resolves the cluster name to its id
/// before filtering on `cluster_id` (comparing the name matched nothing).
#[test]
fn cluster_filter_takes_a_name() {
    let clusters = json!([
        { "id": "c-lab", "name": "lab", "abbr": "LB" },
        { "id": "c-prod", "name": "prod", "abbr": "PR" },
    ]);
    let mut nodes = vec![
        json!({ "hostname": "lab-a", "cluster_id": "c-lab" }),
        json!({ "hostname": "lab-b", "cluster_id": "c-lab" }),
        json!({ "hostname": "web-1", "cluster_id": "c-prod" }),
        json!({ "hostname": "loose", "cluster_id": null }),
    ];

    for needle in ["lab", "LAB", "lb", "c-lab"] {
        let id = crate::admincmd::pick(&clusters, &["name", "abbr"], "cluster", needle).map(|c| c["id"].clone());
        assert_eq!(id.ok(), Some(json!("c-lab")), "{needle}");
    }

    assert!(crate::admincmd::pick(&clusters, &["name", "abbr"], "cluster", "nope").is_err());
    filter_cluster(&mut nodes, "c-lab");
    let names: Vec<&str> = nodes.iter().filter_map(|n| n["hostname"].as_str()).collect();
    assert_eq!(names, ["lab-a", "lab-b"]);
}

#[test]
fn command_results_are_readable() {
    assert_eq!(command_result("ping", &Value::Null), json!("ping: done (no output)"));
    assert_eq!(command_result("x", &json!("active\n")), json!("active"));
    assert_eq!(command_result("x", &json!("{\"active\":true}")), json!({ "active": true }));
}

mod body_tests {
    use serde_json::json;

    use super::super::dns::suffix_body;
    use super::super::nodes::{dns_name_body, rename_body, revoke_body, tags_body};

    #[test]
    fn node_bodies_keep_their_wire_form() {
        assert_eq!(tags_body(vec!["web".into(), "prod".into()]).ok(), Some(json!({ "tags": ["web", "prod"] })));
        assert_eq!(tags_body(Vec::new()).ok(), Some(json!({ "tags": [] })));
        assert_eq!(rename_body("Web 1".into()).ok(), Some(json!({ "name": "Web 1" })));
        assert_eq!(rename_body(String::new()).ok(), Some(json!({ "name": "" })));
        assert_eq!(dns_name_body("web-1".into()).ok(), Some(json!({ "label": "web-1" })));
        assert_eq!(dns_name_body(String::new()).ok(), Some(json!({ "label": "" })));
    }

    #[test]
    fn revoke_bodies_keep_their_wire_form() {
        assert_eq!(
            revoke_body("lab-a".into(), Some("123456".into())).ok(),
            Some(json!({ "confirm_hostname": "lab-a", "totp_code": "123456" }))
        );
        assert_eq!(
            revoke_body("lab-a".into(), None).ok(),
            Some(json!({ "confirm_hostname": "lab-a", "totp_code": null }))
        );
    }

    #[test]
    fn suffix_bodies_keep_their_wire_form() {
        assert_eq!(suffix_body("home.arpa".into()).ok(), Some(json!({ "suffix": "home.arpa" })));
        assert_eq!(suffix_body(String::new()).ok(), Some(json!({ "suffix": "" })));
    }
}
