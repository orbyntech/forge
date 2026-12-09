use serde_json::json;

use super::ContainerRequest;

#[test]
fn an_inspect_sends_only_its_fields() {
    let body = ContainerRequest { op: "inspect".into(), id: "web".into(), reveal_env: true, ..Default::default() };

    assert_eq!(serde_json::to_value(&body).ok(), Some(json!({ "op": "inspect", "id": "web", "reveal_env": true })));
}

#[test]
fn the_other_fields_are_sent_when_set() {
    let body = ContainerRequest {
        op: "logs".into(),
        id: "web".into(),
        image: "nginx:1".into(),
        tail: 50,
        since: "1700000000.5".into(),
        reveal_env: false,
        ids: vec!["web".into()],
    };

    assert_eq!(
        serde_json::to_value(&body).ok(),
        Some(json!({
            "op": "logs", "id": "web", "image": "nginx:1", "tail": 50, "since": "1700000000.5",
            "reveal_env": false, "ids": ["web"],
        }))
    );
}

#[test]
fn a_container_request_reads_missing_fields_as_empty() {
    let body = serde_json::from_value::<ContainerRequest>(json!({ "op": "list" })).ok();

    assert_eq!(body, Some(ContainerRequest { op: "list".into(), ..Default::default() }));
}
