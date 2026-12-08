use serde_json::json;

use super::{DocInput, ReleaseInput};

#[test]
fn a_document_sends_its_environment_even_when_absent() {
    let with = DocInput { yaml: "kind: Deployment\n".into(), environment: Some("prod".into()) };
    let without = DocInput { yaml: String::new(), environment: None };

    assert_eq!(serde_json::to_value(&with).ok(), Some(json!({ "yaml": "kind: Deployment\n", "environment": "prod" })));
    assert_eq!(serde_json::to_value(&without).ok(), Some(json!({ "yaml": "", "environment": null })));
}

#[test]
fn a_document_reads_a_missing_environment_as_none() {
    let body: Option<DocInput> = serde_json::from_value(json!({ "yaml": "x" })).ok();

    assert_eq!(body, Some(DocInput { yaml: "x".into(), environment: None }));
}

#[test]
fn a_release_sends_null_when_absent_and_reads_missing_as_none() {
    assert_eq!(serde_json::to_value(ReleaseInput { release: Some(7) }).ok(), Some(json!({ "release": 7 })));
    assert_eq!(serde_json::to_value(ReleaseInput::default()).ok(), Some(json!({ "release": null })));
    assert_eq!(serde_json::from_value::<ReleaseInput>(json!({})).ok(), Some(ReleaseInput::default()));
}
