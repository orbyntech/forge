//! Tests for the swarm stack helpers and request bodies.

use serde_json::json;

use super::commands::Mode;
use super::run::convert_body;
use super::stacks::{deploy_body, diff_lines, ps_rows};

#[test]
fn diff_marks_added_and_removed_lines() {
    let d = diff_lines("a\nb\nc\n", "a\nc\nd\n");
    assert_eq!(d, vec![" a", "-b", " c", "+d"]);
    assert_eq!(diff_lines("", "x"), vec!["+x"]);
}

#[test]
fn ps_keeps_the_newest_task_per_replica() {
    let st = json!({"services": [{"name": "api", "running": 1, "desired": 1,
        "ports": [{"published": 8080, "target": 80, "protocol": "tcp"}],
        "tasks": [{"id": "t2", "slot": 1, "state": "running"}, {"id": "t1", "slot": 1, "state": "shutdown"}]}]});
    let rows = ps_rows(&st, false);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["task"], "t2");
    assert_eq!(rows[0]["ports"], "8080:80/tcp");
    assert_eq!(ps_rows(&st, true).len(), 2);
}

#[test]
fn stack_deploy_bodies_keep_their_wire_form() {
    assert_eq!(deploy_body(Some(3)).ok(), Some(json!({ "revision": 3 })));
    assert_eq!(deploy_body(None).ok(), Some(json!({ "revision": null })));
}

#[test]
fn convert_bodies_keep_their_wire_form() {
    assert_eq!(convert_body(Mode::Swarm).ok(), Some(json!({ "to": "swarm" })));
    assert_eq!(convert_body(Mode::Default).ok(), Some(json!({ "to": "default" })));
}
