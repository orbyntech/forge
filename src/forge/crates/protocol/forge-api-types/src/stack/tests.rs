use forge_core::ServerId;
use serde_json::json;

use super::{DownInput, PlanInput, ServiceInput};

const NODE: &str = "0190b6a2-7c3e-7a10-8f00-00000000b002";

fn node() -> Option<ServerId> {
    NODE.parse().ok()
}

#[test]
fn a_down_body_sends_both_fields() {
    let one = DownInput { volumes: true, server_id: node() };

    assert_eq!(serde_json::to_value(&one).ok(), Some(json!({ "volumes": true, "server_id": NODE })));
    assert_eq!(serde_json::to_value(DownInput::default()).ok(), Some(json!({ "volumes": false, "server_id": null })));
}

#[test]
fn a_down_body_reads_missing_fields_as_defaults() {
    let body: Option<DownInput> = serde_json::from_value(json!({})).ok();

    assert_eq!(body, Some(DownInput::default()));
    assert!(serde_json::from_value::<DownInput>(json!({ "volume": true })).is_err());
}

#[test]
fn a_service_body_keeps_its_wire_form() {
    let Some(server_id) = node() else { panic!("bad test id") };
    let body = ServiceInput { server_id, action: "restart".into(), services: vec!["web".into()] };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "server_id": NODE, "action": "restart", "services": ["web"] }))
    );

    let minimal: Option<ServiceInput> = serde_json::from_value(json!({ "server_id": NODE, "action": "pull" })).ok();
    assert_eq!(minimal, Some(ServiceInput { server_id, action: "pull".into(), services: Vec::new() }));
}

#[test]
fn a_plan_body_sends_every_field() {
    let body =
        PlanInput { document: "kind: Stack\n".into(), compose: Some("services: {}\n".into()), ..PlanInput::default() };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "document": "kind: Stack\n", "compose": "services: {}\n", "env": null, "environment": null }))
    );

    let minimal: Option<PlanInput> = serde_json::from_value(json!({ "document": "kind: Stack\n" })).ok();
    assert_eq!(minimal, Some(PlanInput { document: "kind: Stack\n".into(), ..PlanInput::default() }));
}
