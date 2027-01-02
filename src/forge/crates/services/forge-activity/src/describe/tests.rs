use serde_json::json;

use super::command::command;
use super::*;

#[test]
fn an_error_is_one_short_line_and_names_its_step() {
    let long = format!("step `rollout`: {}\nTOKEN=secret", "x".repeat(500));
    let (step, line) = short_error(&long);
    assert_eq!(step, Some("rollout"));
    assert_eq!(line.chars().count(), MAX_ERROR + 1);
    assert!(!line.contains("secret"));

    assert_eq!(short_error("the node is offline"), (None, "the node is offline".to_owned()));
    assert_eq!(short_error("").1, "failed without a reason");
}

#[test]
fn commands_read_as_words_without_ids() {
    let title = |v: Value| command(&v).0;

    assert_eq!(title(json!({ "type": "ingress", "op": { "op": "status" } })), "Check the ingress");
    assert_eq!(title(json!({ "type": "site", "action": "apply", "spec": { "name": "shop" } })), "Publish shop");
    assert_eq!(title(json!({ "type": "container", "op": "restart", "id": "shop-1" })), "Restart container shop-1");
    assert_eq!(title(json!({ "type": "container", "op": "restart", "id": "0123456789ab" })), "Restart container");
}

#[test]
fn steps_and_docker_operations_read_as_words() {
    assert_eq!(step_label("await_result"), "Waiting for the node");
    assert_eq!(step_label("some_new_step"), "Some new step");
    assert_eq!(docker_op(&json!({ "op": "image_pull", "image": "nginx:1.27" })), "Pull image nginx:1.27");
    assert_eq!(docker_op(&json!({ "op": "volume_prune" })), "Remove unused volumes");
}
