//! Tests for the agent update request bodies.

use serde_json::json;

use super::{WindowFlags, auto_update_body, rollout_body, update_body};

const NODE_A: &str = "0190b6a2-7c3e-7a10-8f00-00000000a001";
const NODE_B: &str = "0190b6a2-7c3e-7a10-8f00-00000000a002";

fn no_flags() -> WindowFlags {
    WindowFlags { days: None, start: None, end: None, batch: None }
}

#[test]
fn auto_update_bodies_take_the_flags_given() {
    let flags = WindowFlags {
        days: Some(vec!["sat".into(), "sun".into()]),
        start: Some("01:00".into()),
        end: Some("04:30".into()),
        batch: Some(3),
    };

    assert_eq!(
        auto_update_body(true, flags, &json!({})).ok(),
        Some(json!({ "enabled": true, "days": ["sat", "sun"], "start": "01:00", "end": "04:30", "batch": 3 }))
    );
}

#[test]
fn auto_update_bodies_keep_the_stored_window() {
    let cur = json!({ "enabled": true, "days": ["mon"], "start": "22:00", "end": "23:00", "batch": 2 });

    assert_eq!(
        auto_update_body(false, no_flags(), &cur).ok(),
        Some(json!({ "enabled": false, "days": ["mon"], "start": "22:00", "end": "23:00", "batch": 2 }))
    );
}

#[test]
fn auto_update_bodies_fall_back_to_the_defaults() {
    let never_saved = json!({ "enabled": false, "days": [], "start": "", "end": "", "batch": 0 });

    assert_eq!(
        auto_update_body(true, no_flags(), &never_saved).ok(),
        Some(json!({ "enabled": true, "days": [], "start": "02:00", "end": "05:00", "batch": 1 }))
    );
}

#[test]
fn rollout_and_update_bodies_keep_their_wire_form() {
    let ids = [NODE_A.to_owned(), NODE_B.to_owned()];

    assert_eq!(rollout_body(&ids, 2).ok(), Some(json!({ "server_ids": [NODE_A, NODE_B], "batch": 2 })));
    assert_eq!(rollout_body(&[], 1).ok(), Some(json!({ "server_ids": [], "batch": 1 })));
    assert_eq!(update_body(&ids).ok(), Some(json!({ "server_ids": [NODE_A, NODE_B] })));
    assert_eq!(update_body(&[]).ok(), Some(json!({ "server_ids": [] })));
}
