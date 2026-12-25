use super::follow::terminal;
use super::*;

#[test]
fn document_bodies_keep_their_wire_form() {
    assert_eq!(
        doc_body(DocInput {
            yaml: "kind: Deployment\n".into(),
            environment: Some("prod".into()),
            ..DocInput::default()
        })
        .ok(),
        Some(json!({ "yaml": "kind: Deployment\n", "environment": "prod" }))
    );
    assert_eq!(doc_body(DocInput::default()).ok(), Some(json!({ "yaml": "", "environment": null })));

    let flags = DocInput { image: Some("app:2".into()), allow_name_change: true, ..DocInput::default() };
    assert_eq!(
        doc_body(flags).ok(),
        Some(json!({ "yaml": "", "environment": null, "image": "app:2", "allow_name_change": true }))
    );
}

#[test]
fn release_bodies_keep_their_wire_form() {
    assert_eq!(release_body(Some(7), &NameArgs { allow_name_change: false }).ok(), Some(json!({ "release": 7 })));
    assert_eq!(release_body(None, &NameArgs { allow_name_change: false }).ok(), Some(json!({ "release": null })));
}

#[test]
fn artifacts_read_in_one_line() {
    let d = format!("sha256:{}", "a".repeat(64));
    assert_eq!(
        artifact_label(&json!({ "kind": "image", "image": "ghcr.io/x/web:1", "digest": d })),
        "ghcr.io/x/web:1@sha256:aaaaaaaaaaaa"
    );
    assert_eq!(
        artifact_label(&json!({ "kind": "git", "repo": "https://g/x.git", "commit": "b".repeat(40) })),
        "https://g/x.git#bbbbbbbbbbbb"
    );
    assert!(terminal("rolled_back") && !terminal("awaiting_approval"));
}
