//! A service acts only on its own container, whatever else has the name.

use std::path::Path;
use std::time::Duration;

use super::super::error::AppsError;
use super::*;
use crate::docker;

const T: Duration = Duration::from_secs(5);

/// The container of environment `a-b`, service `c`: `forge-app-a-b-c`.
const OF_AB_C: &str =
    r#"{"Id":"1111aaaa","Config":{"Labels":{"forge.app":"a-b/c","forge.slot":"","forge.release":""}}}"#;

fn spec(environment: &str, name: &str) -> AppSpec {
    serde_json::from_value(json!({
        "environment": environment, "name": name, "runtime": "container", "image": "nginx:1.27"
    }))
    .unwrap()
}

/// The method and path of each request the fake Docker saw.
fn requests(seen: &std::sync::Mutex<Vec<String>>) -> Vec<String> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|head| {
            let line = head.lines().next().unwrap_or_default();
            line.trim_end_matches(" HTTP/1.1").replace("http://docker/v1.43", "")
        })
        .collect()
}

async fn refusal(socket: &Path, spec: &AppSpec) -> String {
    let e = make_way(socket, spec, T).await.unwrap_err();
    assert!(matches!(e, AppsError::ContainerNameTaken { .. }), "{e}");

    e.to_string()
}

/// `a`/`b-c` has the same container name as `a-b`/`c`: deploying or removing
/// one never deletes the other's container.
#[tokio::test]
async fn another_services_container_is_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "200 OK", OF_AB_C);
    let other = spec("a", "b-c");
    assert_eq!(other.unit(), spec("a-b", "c").unit());

    let e = refusal(&socket, &other).await;
    assert!(e.contains("forge-app-a-b-c is taken on this node by the Forge service a-b/c"), "{e}");

    // Taking the service off the node still works, and removes nothing.
    remove_current(&socket, &other, T).await.unwrap();
    assert!(current_container(&socket, &other, T).await.is_err(), "nor is it started, stopped or read");

    let seen = requests(&seen);
    assert!(seen.iter().all(|r| r == "GET /containers/forge-app-a-b-c/json"), "{seen:?}");
}

/// A container someone made by hand is left alone, also when it carries
/// `forge.app` to attribute its logs, as the docs describe.
#[tokio::test]
async fn a_container_forge_did_not_deploy_is_left_alone() {
    for body in [
        r#"{"Id":"2222bbbb","Config":{"Labels":{}}}"#,
        r#"{"Id":"2222bbbb","Config":{"Labels":{"forge.app":"a-b/c"}}}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (socket, seen) = fake_docker(dir.path(), "200 OK", body);

        let e = refusal(&socket, &spec("a-b", "c")).await;
        assert!(e.contains("by a container Forge did not deploy"), "{e}");
        assert_eq!(requests(&seen).len(), 1, "only the lookup");
    }
}

/// The service's own container goes, by id, so the name cannot move to
/// another container in between.
#[tokio::test]
async fn the_services_own_container_is_removed_by_id() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "200 OK", OF_AB_C);

    make_way(&socket, &spec("a-b", "c"), T).await.unwrap();
    assert_eq!(
        requests(&seen),
        [
            "GET /containers/forge-app-a-b-c/json",
            "GET /containers/1111aaaa/json",
            "POST /containers/1111aaaa/stop",
            "DELETE /containers/1111aaaa?force=1"
        ],
        "stopped before it is removed, so the app can finish its work"
    );
}

/// A copy in another slot is not the one a step means.
#[tokio::test]
async fn a_container_of_another_slot_is_not_this_one() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, _) = fake_docker(dir.path(), "200 OK", OF_AB_C);
    let mut b = spec("a-b", "c");
    b.slot = "b".into();

    assert!(deployed_container(&socket, &b, T).await.is_err());
}

/// Nothing deployed yet, or removed by hand.
#[tokio::test]
async fn a_missing_container_is_fine() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "404 Not Found", r#"{"message":"No such container"}"#);
    let s = spec("a-b", "c");

    make_way(&socket, &s, T).await.unwrap();
    remove_current(&socket, &s, T).await.unwrap();
    assert_eq!(current_container(&socket, &s, T).await.unwrap(), None);
    assert!(requests(&seen).iter().all(|r| r.starts_with("GET ")));
}

/// An adopted container has no Forge label until the first deploy (D-180):
/// it is acted on by the name the service recorded.
#[tokio::test]
async fn an_adopted_container_is_used_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "204 No Content", "");
    let mut s = spec("a-b", "c");
    s.adopted_container = "legacy-api".into();

    assert_eq!(current_container(&socket, &s, T).await.unwrap().as_deref(), Some("legacy-api"));
    remove_current(&socket, &s, T).await.unwrap();
    assert_eq!(
        requests(&seen),
        [
            "GET /containers/legacy-api/json",
            "POST /containers/legacy-api/stop",
            "DELETE /containers/legacy-api?force=1"
        ]
    );
}

/// A container Docker cannot stop does not block a deploy: the removal is
/// forced, and its error is the one that counts.
#[tokio::test]
async fn a_failed_stop_does_not_keep_the_container() {
    let dir = tempfile::tempdir().unwrap();
    let (socket, seen) = fake_docker(dir.path(), "500 Internal Server Error", r#"{"message":"stuck"}"#);
    let mut s = spec("a-b", "c");
    s.adopted_container = "legacy-api".into();

    assert!(remove_current(&socket, &s, T).await.is_err());
    assert_eq!(requests(&seen).last().unwrap(), "DELETE /containers/legacy-api?force=1");
}

/// Docker gets the container's own stop timeout, not the settings' now.
#[test]
fn the_stop_timeout_comes_from_the_container() {
    let secs = |v: Value| docker::stop_grace(&v).as_secs();

    assert_eq!(secs(json!({ "Config": { "StopTimeout": 300 } })), 300);
    assert_eq!(secs(json!({ "Config": {} })), 0);
    assert_eq!(secs(json!({ "Config": { "StopTimeout": -1 } })), 0, "\"wait for ever\" is not honoured");
    assert_eq!(secs(json!({ "Config": { "StopTimeout": 999_999 } })), 3600);
}
