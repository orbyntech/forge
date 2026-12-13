//! Tests for the cluster Docker Swarm request bodies.

use serde_json::json;

use super::swarm::join_body;
use super::*;

#[test]
fn swarm_join_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        join_body(node.into(), Role::Manager, Some("192.0.2.10".into()), vec!["10.20.0.0/16".into()], true).ok(),
        Some(json!({
            "server_id": node, "role": "manager", "advertise_addr": "192.0.2.10",
            "default_addr_pool": ["10.20.0.0/16"], "autolock": true,
        }))
    );
    assert_eq!(
        join_body(node.into(), Role::Worker, None, Vec::new(), false).ok(),
        Some(json!({
            "server_id": node, "role": "worker", "advertise_addr": null,
            "default_addr_pool": [], "autolock": false,
        }))
    );
}

#[test]
fn region_flags_become_a_patch_body() {
    assert_eq!(
        super::admin::region_body(Some("eu-west".into()), false).ok().flatten(),
        Some(json!({ "region": "eu-west" }))
    );
    assert_eq!(super::admin::region_body(None, true).ok().flatten(), Some(json!({ "region": null })));
    assert_eq!(super::admin::region_body(None, false).ok().flatten(), None);
}
