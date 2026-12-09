use serde_json::json;

use super::{Duplicate, NewGroup, NewProfile, Publish};

#[test]
fn profile_bodies_serialize_every_field() {
    let p = NewProfile { name: "deployers".into(), description: String::new(), actions: vec!["view".into()] };
    let publish = Publish { actions: vec!["view".into(), "deploy".into()], expected_revision: 3 };

    assert_eq!(
        serde_json::to_value(&p).ok(),
        Some(json!({ "name": "deployers", "description": "", "actions": ["view"] }))
    );
    assert_eq!(
        serde_json::to_value(&publish).ok(),
        Some(json!({ "actions": ["view", "deploy"], "expected_revision": 3 }))
    );
    assert_eq!(serde_json::to_value(Duplicate { name: "copy".into() }).ok(), Some(json!({ "name": "copy" })));
}

#[test]
fn a_profile_or_group_without_a_description_reads_as_empty() {
    let p: Option<NewProfile> = serde_json::from_value(json!({ "name": "readers", "actions": [] })).ok();
    let g: Option<NewGroup> = serde_json::from_value(json!({ "name": "ops" })).ok();

    assert_eq!(p, Some(NewProfile { name: "readers".into(), description: String::new(), actions: Vec::new() }));
    assert_eq!(g, Some(NewGroup { name: "ops".into(), description: String::new() }));
}

#[test]
fn access_bodies_refuse_unknown_fields() {
    assert!(serde_json::from_value::<NewGroup>(json!({ "name": "ops", "members": [] })).is_err());
    assert!(serde_json::from_value::<Publish>(json!({ "actions": [], "revision": 1 })).is_err());
}
