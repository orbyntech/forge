//! Tests for the registry request bodies.

use serde_json::json;

use super::{RegistryFlags, RegistryKind, check_outcome, registry_body};

#[test]
fn registry_bodies_keep_their_wire_form() {
    let flags = |kind, allow_push| RegistryFlags {
        kind,
        host: "ghcr.io".into(),
        username: "me".into(),
        secret_stdin: true,
        allow_push,
    };

    assert_eq!(
        registry_body("ghcr".into(), flags(RegistryKind::Ghcr, true), Some("tok-1".into())).ok(),
        Some(json!({
            "name": "ghcr", "kind": "ghcr", "host": "ghcr.io", "username": "me", "secret": "tok-1", "allow_push": true,
        }))
    );
    assert_eq!(
        registry_body("hub".into(), flags(RegistryKind::DockerHub, false), None).ok(),
        Some(json!({
            "name": "hub", "kind": "docker_hub", "host": "ghcr.io", "username": "me", "secret": null,
            "allow_push": false,
        }))
    );
}

#[test]
fn a_refused_sign_in_check_is_an_error() {
    let ok = json!({ "ok": true, "status": "ok", "message": "signed in", "checked_at": 1_765_000_000_000_i64 });
    let refused = json!({ "ok": false, "status": "unauthorized", "message": "the registry refused the credentials" });

    assert!(check_outcome(&ok).is_ok());
    assert_eq!(check_outcome(&refused).err().map(|e| e.code), Some("registry_check_failed".to_owned()));
}
