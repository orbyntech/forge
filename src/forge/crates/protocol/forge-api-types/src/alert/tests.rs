use serde_json::json;

use super::NoteInput;

#[test]
fn note_has_the_wire_form_the_cli_sent() {
    let body = NoteInput { note: "on it".into() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "note": "on it" })));
}

#[test]
fn note_reads_an_empty_body_as_no_note() {
    let body: Option<NoteInput> = serde_json::from_value(json!({})).ok();

    assert_eq!(body, Some(NoteInput::default()));
}

#[test]
fn note_refuses_unknown_fields() {
    let body: Result<NoteInput, _> = serde_json::from_value(json!({ "note": "x", "text": "y" }));

    assert!(body.is_err());
}

#[test]
fn alarm_stats_have_the_wire_form_the_console_reads() {
    use forge_core::AlertRuleId;

    use super::{AlarmDay, AlarmStats, DeliveryCounts, RuleFired};

    let rule = AlertRuleId::new();
    let stats = AlarmStats {
        per_day: vec![AlarmDay { t: 0, fired: 2, resolved: 1 }],
        per_rule: vec![RuleFired { rule_id: rule, rule_name: "CPU high".into(), fired: 2 }],
        mttr_ms: None,
        deliveries: DeliveryCounts { sent: 3, failed: 1, pending: 0 },
    };

    assert_eq!(
        serde_json::to_value(&stats).ok(),
        Some(json!({
            "per_day": [{ "t": 0, "fired": 2, "resolved": 1 }],
            "per_rule": [{ "rule_id": rule.to_string(), "rule_name": "CPU high", "fired": 2 }],
            "mttr_ms": null,
            "deliveries": { "sent": 3, "failed": 1, "pending": 0 },
        }))
    );
}
