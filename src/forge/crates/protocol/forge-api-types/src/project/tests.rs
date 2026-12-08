use serde_json::json;

use super::{CreateProject, UpdateProject};

#[test]
fn create_has_the_wire_form_the_cli_sent() {
    let body = CreateProject { name: "shop".into(), description: "Web shop".into() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "name": "shop", "description": "Web shop" })));
}

#[test]
fn create_reads_a_missing_description_as_empty() {
    let body: Option<CreateProject> = serde_json::from_value(json!({ "name": "shop" })).ok();

    assert_eq!(body, Some(CreateProject { name: "shop".into(), description: String::new() }));
}

#[test]
fn update_sends_only_what_was_given() {
    let name = UpdateProject { name: Some("store".into()), description: None };
    let description = UpdateProject { name: None, description: Some(String::new()) };

    assert_eq!(serde_json::to_value(&name).ok(), Some(json!({ "name": "store" })));
    assert_eq!(serde_json::to_value(&description).ok(), Some(json!({ "description": "" })));
}

#[test]
fn update_reads_missing_fields_as_none() {
    let body: Option<UpdateProject> = serde_json::from_value(json!({})).ok();

    assert_eq!(body, Some(UpdateProject::default()));
}
