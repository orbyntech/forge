use forge_core::model::Server;
use serde_json::{Value, json};

use super::ServerView;

fn server() -> Server {
    let id = "00000000-0000-0000-0000-000000000001";

    serde_json::from_value(json!({
        "id": id, "workspace_id": id, "environment_id": null, "cluster_id": null,
        "hostname": "lab-a", "os": "linux", "arch": "x86_64", "agent_version": "0.0.3",
        "status": "online", "last_seen_at": null, "cert_serial": null, "cert_not_after": null,
        "created_at": 1,
    }))
    .expect("a server")
}

/// What the handlers returned before the view: the record patched with the extra fields.
fn patched(server: &Server, extra: &[(&str, Value)]) -> Value {
    let mut v = serde_json::to_value(server).expect("serialise");

    for (k, x) in extra {
        v[*k] = x.clone();
    }

    v
}

#[test]
fn the_list_view_matches_the_patched_record() {
    let s = server();
    let facts = json!({"cpus": 4});
    let expected = patched(&s, &[("facts", facts.clone()), ("tags", json!(["dc:fra1"]))]);
    let view = ServerView { server: s, facts, tags: vec!["dc:fra1".into()], dns: None };

    assert_eq!(serde_json::to_value(&view).expect("serialise"), expected);
}

#[test]
fn the_single_view_keeps_a_null_dns() {
    let s = server();
    let expected = patched(&s, &[("facts", json!({})), ("tags", json!([])), ("dns", Value::Null)]);
    let view = ServerView { server: s, facts: json!({}), tags: vec![], dns: Some(Value::Null) };

    assert_eq!(serde_json::to_value(&view).expect("serialise"), expected);
}
