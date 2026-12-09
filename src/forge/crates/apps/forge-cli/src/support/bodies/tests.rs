//! Tests for the services and stacks request bodies.

use serde_json::json;

use super::*;

#[test]
fn watch_bodies_keep_their_wire_form() {
    assert_eq!(
        watch_body(15, Some("02:00-04:00".into())).ok(),
        Some(json!({ "interval_minutes": 15, "window": "02:00-04:00" }))
    );
    assert_eq!(watch_body(5, None).ok(), Some(json!({ "interval_minutes": 5, "window": null })));
}

#[test]
fn convert_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        convert_body(Some("shop".into()), Some(node.into()), true).ok(),
        Some(json!({ "name": "shop", "server_id": node, "dry_run": true }))
    );
    assert_eq!(convert_body(None, None, true).ok(), Some(json!({ "name": null, "server_id": null, "dry_run": true })));
    assert_eq!(
        convert_body(Some("shop".into()), Some(node.into()), false).ok(),
        Some(json!({ "name": "shop", "server_id": node }))
    );
    assert_eq!(convert_body(None, None, false).ok(), Some(json!({ "name": null, "server_id": null })));
}

#[test]
fn stack_down_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(down_body(true, Some(node.into())).ok(), Some(json!({ "volumes": true, "server_id": node })));
    assert_eq!(down_body(false, None).ok(), Some(json!({ "volumes": false, "server_id": null })));
}

#[test]
fn stack_service_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        stack_service_body(node.into(), "restart".into(), vec!["web".into(), "db".into()]).ok(),
        Some(json!({ "server_id": node, "action": "restart", "services": ["web", "db"] }))
    );
    assert_eq!(
        stack_service_body(node.into(), "pull".into(), Vec::new()).ok(),
        Some(json!({ "server_id": node, "action": "pull", "services": [] }))
    );
}
