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
