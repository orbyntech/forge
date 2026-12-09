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
