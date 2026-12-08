use forge_core::ServerId;
use serde_json::json;

use super::{ConvertInput, ScaleInput, WatchInput};

const NODE: &str = "0190b6a2-7c3e-7a10-8f00-00000000b002";

fn node() -> Option<ServerId> {
    NODE.parse().ok()
}

#[test]
fn a_watch_sends_its_window_even_when_absent() {
    let with = WatchInput { interval_minutes: 15, window: Some("02:00-04:00".into()) };
    let without = WatchInput { interval_minutes: 5, window: None };

    assert_eq!(serde_json::to_value(&with).ok(), Some(json!({ "interval_minutes": 15, "window": "02:00-04:00" })));
    assert_eq!(serde_json::to_value(&without).ok(), Some(json!({ "interval_minutes": 5, "window": null })));
}

#[test]
fn a_watch_reads_a_missing_window_and_refuses_unknown_fields() {
    let body: Option<WatchInput> = serde_json::from_value(json!({ "interval_minutes": 5 })).ok();

    assert_eq!(body, Some(WatchInput { interval_minutes: 5, window: None }));
    assert!(serde_json::from_value::<WatchInput>(json!({ "interval_minutes": 5, "every": 1 })).is_err());
}

#[test]
fn a_conversion_sends_dry_run_only_when_set() {
    let dry = ConvertInput { name: Some("shop".into()), server_id: node(), dry_run: true };
    let real = ConvertInput { name: None, server_id: None, dry_run: false };

    assert_eq!(serde_json::to_value(&dry).ok(), Some(json!({ "name": "shop", "server_id": NODE, "dry_run": true })));
    assert_eq!(serde_json::to_value(&real).ok(), Some(json!({ "name": null, "server_id": null })));
}

#[test]
fn a_conversion_reads_an_empty_body_and_refuses_unknown_fields() {
    let body: Option<ConvertInput> = serde_json::from_value(json!({})).ok();

    assert_eq!(body, Some(ConvertInput::default()));
    assert!(serde_json::from_value::<ConvertInput>(json!({ "stack": "x" })).is_err());
}

#[test]
fn a_scale_sends_its_replicas() {
    assert_eq!(serde_json::to_value(ScaleInput { replicas: 3 }).ok(), Some(json!({ "replicas": 3 })));
    assert_eq!(serde_json::from_value::<ScaleInput>(json!({ "replicas": 2 })).ok(), Some(ScaleInput { replicas: 2 }));
}
