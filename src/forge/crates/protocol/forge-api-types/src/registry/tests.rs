use forge_core::registries::RegistryKind;
use serde_json::json;

use super::RegistryBody;

#[test]
fn a_registry_keeps_its_wire_form() {
    let body = RegistryBody {
        name: "ghcr".into(),
        kind: RegistryKind::Ghcr,
        host: "ghcr.io".into(),
        username: "me".into(),
        secret: Some("tok-1".into()),
        allow_push: true,
    };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "name": "ghcr", "kind": "ghcr", "host": "ghcr.io", "username": "me", "secret": "tok-1", "allow_push": true,
        }))
    );
}

#[test]
fn a_registry_reads_missing_fields_as_empty() {
    let body: Option<RegistryBody> =
        serde_json::from_value(json!({ "name": "hub", "kind": "docker_hub", "host": "docker.io" })).ok();

    assert!(body.is_some_and(|b| b.kind == RegistryKind::DockerHub
        && b.username.is_empty()
        && b.secret.is_none()
        && !b.allow_push));
    assert!(serde_json::from_value::<RegistryBody>(json!({ "name": "x", "kind": "quay", "host": "quay.io" })).is_err());
}
