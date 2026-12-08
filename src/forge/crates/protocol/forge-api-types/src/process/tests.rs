use serde_json::json;

use super::{PriorityInput, SignalInput};

#[test]
fn a_signal_keeps_its_wire_form() {
    let body = SignalInput { start_time: 1_700_000_000, signal: "kill".into(), tree: true };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({ "start_time": 1_700_000_000_u64, "signal": "kill", "tree": true }))
    );
}

#[test]
fn a_signal_reads_a_missing_tree_as_false() {
    let body = serde_json::from_value::<SignalInput>(json!({ "start_time": 5, "signal": "term" })).ok();

    assert_eq!(body, Some(SignalInput { start_time: 5, signal: "term".into(), tree: false }));
    assert!(serde_json::from_value::<SignalInput>(json!({ "start_time": 5, "signal": "term", "pid": 1 })).is_err());
}

#[test]
fn a_priority_sends_both_fields() {
    let nice = PriorityInput { start_time: 1_700_000_000, nice: Some(-5), class: None };
    let class = PriorityInput { start_time: 1_700_000_000, nice: None, class: Some("high".into()) };

    assert_eq!(
        serde_json::to_value(&nice).ok(),
        Some(json!({ "start_time": 1_700_000_000_u64, "nice": -5, "class": null }))
    );
    assert_eq!(
        serde_json::to_value(&class).ok(),
        Some(json!({ "start_time": 1_700_000_000_u64, "nice": null, "class": "high" }))
    );
}

#[test]
fn a_priority_reads_missing_fields_as_none() {
    let body = serde_json::from_value::<PriorityInput>(json!({ "start_time": 5 })).ok();

    assert_eq!(body, Some(PriorityInput { start_time: 5, nice: None, class: None }));
}
