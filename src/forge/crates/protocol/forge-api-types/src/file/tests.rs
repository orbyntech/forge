use serde_json::json;

use super::*;

#[test]
fn uploads_have_the_wire_form_the_cli_sent() {
    let mode = BeginUpload {
        root: None,
        path: "a/b.txt".into(),
        size: 12,
        overwrite: Some(OverwriteBody::Mode("never".into())),
    };
    let version = BeginUpload {
        root: Some("app:web".into()),
        path: "b.txt".into(),
        size: 5,
        overwrite: Some(OverwriteBody::Version { version: "v1".into() }),
    };

    assert_eq!(
        serde_json::to_value(&mode).ok(),
        Some(json!({ "root": null, "path": "a/b.txt", "size": 12, "overwrite": "never" }))
    );
    assert_eq!(
        serde_json::to_value(&version).ok(),
        Some(json!({ "root": "app:web", "path": "b.txt", "size": 5, "overwrite": { "version": "v1" } }))
    );
    assert_eq!(serde_json::to_value(CommitBody { sha256: "ab".into() }).ok(), Some(json!({ "sha256": "ab" })));
}

#[test]
fn uploads_read_both_overwrite_forms_and_none() {
    let read = |v| serde_json::from_value::<BeginUpload>(v).ok().map(|b| b.overwrite);

    assert_eq!(read(json!({ "path": "a", "size": 1 })), Some(None));
    assert_eq!(
        read(json!({ "path": "a", "size": 1, "overwrite": "always" })),
        Some(Some(OverwriteBody::Mode("always".into())))
    );
    assert_eq!(
        read(json!({ "path": "a", "size": 1, "overwrite": { "version": "v2" } })),
        Some(Some(OverwriteBody::Version { version: "v2".into() }))
    );
}

#[test]
fn changes_have_the_wire_form_the_cli_sent() {
    let mkdir = MkdirBody { root: None, path: "a".into(), parents: true };
    let from_to = FromTo { root: Some("app:web".into()), from: "a".into(), to: "b".into(), overwrite: false };
    let delete = DeleteBody { root: None, path: "a".into(), permanent: true };
    let save = SaveBody { root: None, path: "a.txt".into(), content_b64: "aGk=".into(), version: None };

    assert_eq!(serde_json::to_value(&mkdir).ok(), Some(json!({ "root": null, "path": "a", "parents": true })));
    assert_eq!(
        serde_json::to_value(&from_to).ok(),
        Some(json!({ "root": "app:web", "from": "a", "to": "b", "overwrite": false }))
    );
    assert_eq!(serde_json::to_value(&delete).ok(), Some(json!({ "root": null, "path": "a", "permanent": true })));
    assert_eq!(
        serde_json::to_value(&save).ok(),
        Some(json!({ "root": null, "path": "a.txt", "content_b64": "aGk=", "version": null }))
    );
}

#[test]
fn changes_read_minimal_bodies() {
    assert_eq!(
        serde_json::from_value(json!({ "path": "a" })).ok(),
        Some(MkdirBody { root: None, path: "a".into(), parents: false })
    );
    assert_eq!(
        serde_json::from_value(json!({ "from": "a", "to": "b" })).ok(),
        Some(FromTo { root: None, from: "a".into(), to: "b".into(), overwrite: false })
    );
    assert_eq!(
        serde_json::from_value(json!({ "path": "a" })).ok(),
        Some(DeleteBody { root: None, path: "a".into(), permanent: false })
    );
    assert_eq!(
        serde_json::from_value(json!({ "path": "a", "content_b64": "" })).ok(),
        Some(SaveBody { root: None, path: "a".into(), content_b64: String::new(), version: None })
    );
}

#[test]
fn bulk_bodies_have_the_wire_form_the_cli_sent() {
    let chown = ChownBody {
        root: None,
        path: "a".into(),
        owner: None,
        group: Some("adm".into()),
        recursive: true,
        dry_run: false,
    };
    let extract =
        ExtractBody { root: Some("app:web".into()), archive: "a.zip".into(), dest: "out".into(), replace: false };
    let bulk = BulkBody {
        root: None,
        action: BulkAction::Move,
        paths: vec!["a".into(), "b".into()],
        to: Some("c".into()),
        overwrite: true,
    };

    assert_eq!(
        serde_json::to_value(&chown).ok(),
        Some(json!({ "root": null, "path": "a", "owner": null, "group": "adm", "recursive": true, "dry_run": false }))
    );
    assert_eq!(
        serde_json::to_value(&extract).ok(),
        Some(json!({ "root": "app:web", "archive": "a.zip", "dest": "out", "replace": false }))
    );
    assert_eq!(
        serde_json::to_value(&bulk).ok(),
        Some(json!({ "root": null, "action": "move", "paths": ["a", "b"], "to": "c", "overwrite": true }))
    );
}

#[test]
fn bulk_bodies_read_minimal_bodies() {
    let actions = [BulkAction::Copy, BulkAction::Move, BulkAction::Trash, BulkAction::Delete]
        .map(|a| serde_json::to_value(a).ok());

    assert_eq!(actions, [Some(json!("copy")), Some(json!("move")), Some(json!("trash")), Some(json!("delete"))]);
    assert_eq!(
        serde_json::from_value(json!({ "path": "a" })).ok(),
        Some(ChownBody { path: "a".into(), ..ChownBody::default() })
    );
    assert_eq!(
        serde_json::from_value(json!({ "archive": "a.zip", "dest": "out" })).ok(),
        Some(ExtractBody { root: None, archive: "a.zip".into(), dest: "out".into(), replace: false })
    );
    assert_eq!(
        serde_json::from_value(json!({ "action": "trash", "paths": ["a"] })).ok(),
        Some(BulkBody { root: None, action: BulkAction::Trash, paths: vec!["a".into()], to: None, overwrite: false })
    );
}

#[test]
fn trash_bodies_keep_their_wire_form() {
    let restore = TrashBody { root: Some("app:web".into()), id: Some("t1".into()), overwrite: true };

    assert_eq!(serde_json::to_value(&restore).ok(), Some(json!({ "root": "app:web", "id": "t1", "overwrite": true })));
    assert_eq!(serde_json::from_value(json!({})).ok(), Some(TrashBody::default()));
}
