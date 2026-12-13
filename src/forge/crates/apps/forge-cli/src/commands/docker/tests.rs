//! Tests for the Docker request bodies.

use serde_json::json;

use super::inspect_body;

#[test]
fn inspect_bodies_keep_their_wire_form() {
    assert_eq!(
        inspect_body("web".into(), true).ok(),
        Some(json!({ "op": "inspect", "id": "web", "reveal_env": true }))
    );
    assert_eq!(
        inspect_body("web".into(), false).ok(),
        Some(json!({ "op": "inspect", "id": "web", "reveal_env": false }))
    );
}

#[test]
fn ps_queries_and_rows() {
    use super::fleet::{ps_path, ps_rows};

    assert_eq!(ps_path(None, None), "/api/v1/docker/containers");
    assert_eq!(ps_path(Some("c1"), Some("n1")), "/api/v1/docker/containers?cluster=c1&node=n1");

    let v = json!({ "nodes": [
        { "node_id": "n1", "node_name": "lab-b", "ok": true, "containers": [
            { "id": "0123456789abcdef", "name": "web", "image": "nginx:1.27", "state": "running", "status": "Up 2 hours" },
        ] },
        { "node_id": "n2", "node_name": "lab-c", "ok": false, "error": "the node did not answer in time" },
    ] });
    let Ok((rows, failed)) = ps_rows(&v) else { panic!("rows") };

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], "0123456789ab");
    assert_eq!(rows[0]["node"], "lab-b");
    assert_eq!(failed, vec!["lab-c: the node did not answer in time".to_owned()]);
}
