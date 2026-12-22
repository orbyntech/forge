//! Tests for the registry request bodies.

use clap::Parser;
use serde_json::json;

use super::{
    RegistriesCmd, RegistryChanges, RegistryFlags, RegistryKind, check_outcome, find_current, registry_body,
    update_body,
};
use crate::{Cli, Cmd};

#[test]
fn registry_bodies_keep_their_wire_form() {
    let flags = |kind, allow_push| RegistryFlags {
        kind,
        host: "ghcr.io".into(),
        username: "me".into(),
        secret_stdin: true,
        allow_push: Some(allow_push),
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

/// What `GET /api/v1/registries` lists for one registry that may push.
fn listed() -> serde_json::Value {
    json!([{
        "id": "reg-1", "workspace_id": "ws", "name": "ghcr", "kind": "ghcr", "host": "ghcr.io",
        "username": "me", "allow_push": true, "created_by": "user:u", "created_at": 1, "updated_at": 1,
    }])
}

fn no_changes() -> RegistryChanges {
    RegistryChanges { kind: None, host: None, username: None, secret_stdin: false, allow_push: None }
}

#[test]
fn an_update_keeps_every_field_it_was_not_given() {
    let current = || find_current(&listed(), "reg-1").unwrap();

    // Nothing given: the registry is sent back as it is, push stays on.
    assert_eq!(
        update_body(current(), None, no_changes(), None).ok(),
        Some(json!({
            "name": "ghcr", "kind": "ghcr", "host": "ghcr.io", "username": "me", "secret": null, "allow_push": true,
        }))
    );

    // Only what was given changes.
    let changes = RegistryChanges { username: Some("bot".into()), allow_push: Some(false), ..no_changes() };
    assert_eq!(
        update_body(current(), Some("ghcr-ci".into()), changes, Some("tok-2".into())).ok(),
        Some(json!({
            "name": "ghcr-ci", "kind": "ghcr", "host": "ghcr.io", "username": "bot", "secret": "tok-2",
            "allow_push": false,
        }))
    );

    assert_eq!(find_current(&listed(), "reg-2").err().map(|e| e.code), Some("not_found".to_owned()));
}

#[test]
fn allow_push_takes_an_optional_bool() {
    let push = |args: &[&str]| {
        let mut argv = vec!["forge", "registries", "update", "ghcr"];
        argv.extend_from_slice(args);

        match Cli::try_parse_from(argv).map(|c| c.cmd) {
            Ok(Cmd::Registries(RegistriesCmd::Update { changes, .. })) => changes.allow_push,
            other => panic!("{other:?}"),
        }
    };

    assert_eq!(push(&[]), None, "left out keeps the current value");
    assert_eq!(push(&["--allow-push"]), Some(true), "a bare flag still means true");
    assert_eq!(push(&["--allow-push", "false"]), Some(false));
    assert_eq!(push(&["--allow-push=true"]), Some(true));
}
