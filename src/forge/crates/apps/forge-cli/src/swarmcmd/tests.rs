//! Tests for the swarm stack helpers.

use serde_json::json;

use super::stacks::{diff_lines, ps_rows};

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
