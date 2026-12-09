use forge_core::ServerId;
use forge_core::swarm::MemberRole;
use serde_json::json;

use super::{JoinInput, SwarmDeployInput};

const NODE: &str = "0190b6a2-7c3e-7a10-8f00-00000000b002";

fn node() -> ServerId {
    let Ok(id) = NODE.parse() else { panic!("bad test id") };

    id
}

#[test]
fn a_join_body_sends_every_field() {
    let body = JoinInput {
        server_id: node(),
        role: MemberRole::Worker,
        advertise_addr: None,
        default_addr_pool: Vec::new(),
        autolock: false,
    };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "server_id": NODE, "role": "worker", "advertise_addr": null,
            "default_addr_pool": [], "autolock": false,
        }))
    );
}

#[test]
fn a_join_body_needs_only_the_node_and_role() {
    let body: Option<JoinInput> = serde_json::from_value(json!({ "server_id": NODE, "role": "manager" })).ok();

    assert_eq!(
        body,
        Some(JoinInput {
            server_id: node(),
            role: MemberRole::Manager,
            advertise_addr: None,
            default_addr_pool: Vec::new(),
            autolock: false,
        })
    );
}

#[test]
fn a_swarm_deploy_body_keeps_its_wire_form() {
    assert_eq!(serde_json::to_value(SwarmDeployInput { revision: Some(3) }).ok(), Some(json!({ "revision": 3 })));
    assert_eq!(serde_json::to_value(SwarmDeployInput::default()).ok(), Some(json!({ "revision": null })));

    let body: Option<SwarmDeployInput> = serde_json::from_value(json!({})).ok();
    assert_eq!(body, Some(SwarmDeployInput::default()));
}
