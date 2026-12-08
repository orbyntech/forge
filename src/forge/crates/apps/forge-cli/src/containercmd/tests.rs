//! Tests for the container platform request bodies.

use serde_json::json;

use super::cluster::join_body;
use super::registries::{RegistryFlags, RegistryKind, registry_body};
use super::*;

#[test]
fn swarm_join_bodies_keep_their_wire_form() {
    let node = "0190b6a2-7c3e-7a10-8f00-00000000b002";

    assert_eq!(
        join_body(node.into(), Role::Manager, Some("192.0.2.10".into()), vec!["10.20.0.0/16".into()], true).ok(),
        Some(json!({
            "server_id": node, "role": "manager", "advertise_addr": "192.0.2.10",
            "default_addr_pool": ["10.20.0.0/16"], "autolock": true,
        }))
    );
    assert_eq!(
        join_body(node.into(), Role::Worker, None, Vec::new(), false).ok(),
        Some(json!({
            "server_id": node, "role": "worker", "advertise_addr": null,
            "default_addr_pool": [], "autolock": false,
        }))
    );
}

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
