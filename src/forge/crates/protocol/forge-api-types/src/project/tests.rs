use forge_core::model::ProjectColor;
use serde_json::json;

use super::{CreateProject, UpdateProject};

#[test]
fn create_has_the_wire_form_the_cli_sent() {
    let body = CreateProject { name: "shop".into(), description: "Web shop".into(), owner: None, color: None };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "name": "shop", "description": "Web shop" })));
}

#[test]
fn create_reads_a_missing_description_as_empty() {
    let body: Option<CreateProject> = serde_json::from_value(json!({ "name": "shop" })).ok();

    assert_eq!(body, Some(CreateProject { name: "shop".into(), description: String::new(), owner: None, color: None }));
}

#[test]
fn create_takes_an_owner_and_a_palette_colour() {
    let body: Option<CreateProject> =
        serde_json::from_value(json!({ "name": "shop", "owner": "web team", "color": "teal" })).ok();

    assert_eq!(body.as_ref().and_then(|b| b.owner.as_deref()), Some("web team"));
    assert_eq!(body.and_then(|b| b.color), Some(ProjectColor::Teal));
    assert!(serde_json::from_value::<CreateProject>(json!({ "name": "shop", "color": "pink" })).is_err());
}

#[test]
fn update_sends_only_what_was_given() {
    let name = UpdateProject { name: Some("store".into()), ..UpdateProject::default() };
    let description = UpdateProject { description: Some(String::new()), ..UpdateProject::default() };
    let cleared = UpdateProject { color: Some(None), ..UpdateProject::default() };

    assert_eq!(serde_json::to_value(&name).ok(), Some(json!({ "name": "store" })));
    assert_eq!(serde_json::to_value(&description).ok(), Some(json!({ "description": "" })));
    assert_eq!(serde_json::to_value(&cleared).ok(), Some(json!({ "color": null })));
}

#[test]
fn update_reads_missing_fields_as_none_and_null_as_clear() {
    let body: Option<UpdateProject> = serde_json::from_value(json!({})).ok();
    let clear: Option<UpdateProject> = serde_json::from_value(json!({ "owner": null })).ok();

    assert_eq!(body, Some(UpdateProject::default()));
    assert_eq!(clear, Some(UpdateProject { owner: Some(None), ..UpdateProject::default() }));
}
