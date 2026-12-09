use std::str::FromStr;

use forge_core::ServerId;
use serde_json::json;

use super::{AutoUpdateInput, RolloutRequest, UpdateMany};

const NODE: &str = "0190b6a2-7c3e-7a10-8f00-00000000a001";

fn node() -> Option<ServerId> {
    ServerId::from_str(NODE).ok()
}

#[test]
fn a_rollout_keeps_its_wire_form() {
    let body = RolloutRequest { server_ids: node().into_iter().collect(), batch: 2 };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "server_ids": [NODE], "batch": 2 })));
    assert_eq!(
        serde_json::from_value::<RolloutRequest>(json!({ "batch": 1 })).ok(),
        Some(RolloutRequest { server_ids: Vec::new(), batch: 1 })
    );
    assert!(serde_json::from_value::<RolloutRequest>(json!({ "server_ids": ["lab-a"], "batch": 1 })).is_err());
}

#[test]
fn an_auto_update_window_keeps_its_wire_form() {
    let body = AutoUpdateInput {
        enabled: true,
        days: vec!["sat".into(), "sun".into()],
        start: "01:00".into(),
        end: "04:30".into(),
        batch: 3,
    };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "enabled": true, "days": ["sat", "sun"], "start": "01:00", "end": "04:30", "batch": 3 }))
    );
}

#[test]
fn an_auto_update_window_reads_missing_fields_as_the_defaults() {
    let body = serde_json::from_value::<AutoUpdateInput>(json!({ "enabled": false })).ok();

    assert_eq!(
        body,
        Some(AutoUpdateInput {
            enabled: false,
            days: Vec::new(),
            start: "02:00".into(),
            end: "05:00".into(),
            batch: 1
        })
    );
    assert!(serde_json::from_value::<AutoUpdateInput>(json!({ "enabled": true, "at": "02:00" })).is_err());
}

#[test]
fn an_update_keeps_its_wire_form() {
    let body = UpdateMany { server_ids: node().into_iter().collect() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "server_ids": [NODE] })));
    assert_eq!(serde_json::to_value(UpdateMany::default()).ok(), Some(json!({ "server_ids": [] })));
    assert_eq!(serde_json::from_value::<UpdateMany>(json!({})).ok(), Some(UpdateMany::default()));
}
