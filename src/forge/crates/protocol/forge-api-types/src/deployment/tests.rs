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

#[test]
fn a_feed_row_has_the_wire_form_the_console_reads() {
    use forge_core::deploy::{DeploymentKind, DeploymentState};
    use forge_core::{DeploymentId, ServiceId, Timestamp};

    use super::DeploymentRow;

    let (id, service) = (DeploymentId::new(), ServiceId::new());
    let row = DeploymentRow {
        id,
        service_id: service,
        service_name: Some("web".into()),
        environment_id: None,
        project_id: None,
        status: DeploymentState::RolledBack,
        kind: DeploymentKind::Apply,
        release: 7,
        principal: "user:alice".into(),
        created_at: Timestamp(1_000),
        finished_at: None,
    };

    assert_eq!(
        serde_json::to_value(&row).ok(),
        Some(json!({
            "id": id.to_string(),
            "service_id": service.to_string(),
            "service_name": "web",
            "environment_id": null,
            "project_id": null,
            "status": "rolled_back",
            "kind": "apply",
            "release": 7,
            "principal": "user:alice",
            "created_at": 1_000,
            "finished_at": null,
        }))
    );
}

#[test]
fn stats_are_a_list_of_buckets() {
    use super::{DeploymentBucket, DeploymentStats};

    let stats = DeploymentStats { buckets: vec![DeploymentBucket { t: 0, total: 3, failed: 1, rolled_back: 1 }] };

    assert_eq!(
        serde_json::to_value(&stats).ok(),
        Some(json!({ "buckets": [{ "t": 0, "total": 3, "failed": 1, "rolled_back": 1 }] }))
    );
}
