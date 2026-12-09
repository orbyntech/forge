use serde_json::json;

use super::*;

#[test]
fn modes_and_queries_render() {
    assert_eq!(mode_str(Some(0o754)), "rwxr-xr--");
    assert_eq!(mode_str(None), "-");
    assert_eq!(
        query(Some("app:web"), "a b/c.txt", &[("offset", "5".into())]),
        "?path=a+b%2Fc.txt&root=app%3Aweb&offset=5"
    );
    assert_eq!(ts(Some(0)), "1970-01-01 00:00");
}

#[test]
fn modes_parse_as_octal() {
    assert_eq!(parse_mode("644").ok().as_deref(), Some("0644"));
    assert_eq!(parse_mode("0755").ok().as_deref(), Some("0755"));
    assert_eq!(parse_mode("0o4750").ok().as_deref(), Some("4750"));
    assert_eq!(parse_mode("0").ok().as_deref(), Some("0000"));
    assert!(parse_mode("0899").is_err());
    assert!(parse_mode("17777").is_err());
    assert!(parse_mode("rwx").is_err());
}

#[test]
fn owner_specs_split() {
    let p = |s| parse_owner(s).ok();
    assert_eq!(p("www-data"), Some((Some("www-data".into()), None)));
    assert_eq!(p("root:adm"), Some((Some("root".into()), Some("adm".into()))));
    assert_eq!(p(":adm"), Some((None, Some("adm".into()))));
    assert_eq!(p("root:"), Some((Some("root".into()), None)));
    assert!(parse_owner(":").is_err());
    assert!(parse_owner("").is_err());
}

#[test]
fn renames_stay_in_the_folder() {
    assert_eq!(sibling("etc/app/a.conf", "b.conf").ok().as_deref(), Some("etc/app/b.conf"));
    assert_eq!(sibling("a.conf", "b.conf").ok().as_deref(), Some("b.conf"));
    assert_eq!(sibling("/srv/dir/", "new").ok().as_deref(), Some("/srv/new"));
    assert!(sibling("a", "x/y").is_err());
    assert!(sibling("a", "..").is_err());
    assert!(sibling("a", "").is_err());
}

#[test]
fn bulk_actions_match_the_api() {
    let names: Vec<_> =
        [BulkAction::Copy, BulkAction::Move, BulkAction::Trash, BulkAction::Delete].map(BulkAction::as_str).into();
    assert_eq!(names, ["copy", "move", "trash", "delete"]);
}

#[test]
fn the_command_line_parses() {
    use clap::Parser;
    #[derive(Parser)]
    struct T {
        #[command(subcommand)]
        c: FilesCmd,
    }
    let ok = |args: &[&str]| T::try_parse_from(std::iter::once("t").chain(args.iter().copied())).is_ok();
    assert!(ok(&["chmod", "web1", "0644", "/srv/a", "-R", "--dry-run"]));
    assert!(ok(&["chown", "web1", "www-data:www-data", "/srv/a"]));
    assert!(ok(&["compress", "web1", "/tmp/a.zip", "/srv/a", "/srv/b"]));
    assert!(!ok(&["compress", "web1", "/tmp/a.zip"]));
    assert!(ok(&["bulk", "web1", "move", "/a", "/b", "--to", "/c"]));
    assert!(!ok(&["bulk", "web1", "shred", "/a"]));
    assert!(ok(&["archive", "web1", "out.zip", "/a", "/b"]));
    assert!(ok(&["sftp", "grant", "web1", "--name", "vendor", "--root", "app:web", "--write", "--minutes", "30"]));
    assert!(ok(&["sftp", "revoke", "web1", "g1", "--yes"]));
    assert!(ok(&["sftp", "list"]));
    assert!(ok(&["sftp", "list", "--status", "active", "--search", "vendor"]));
    assert!(ok(&["sftp", "list", "web1"]));
    assert!(ok(&["sftp", "get", "web1", "g1"]));
    assert!(ok(&["sftp", "update", "web1", "g1", "--write", "false", "--minutes", "120", "--any-ip"]));
    assert!(!ok(&["sftp", "update", "web1", "g1", "--minutes", "5", "--never"]));
    assert!(ok(&["sftp", "update", "web1", "g1", "--never", "--no-transfer-limit"]));
    assert!(ok(&["sftp", "reset-password", "web1", "g1", "--yes"]));
    assert!(ok(&["sftp", "grant", "web1", "--name", "x", "--never"]));
    assert!(ok(&["rename", "web1", "/srv/a.txt", "b.txt"]));
    assert!(ok(&["touch", "web1", "/srv/new.txt"]));
}

#[test]
fn upload_bodies_keep_their_wire_form() {
    let never = upload_body(None, "a/b.txt", 12, false, None).ok();
    let always = upload_body(Some("app:web"), "b.txt", 0, true, None).ok();
    let version = upload_body(Some("app:web"), "b.txt", 5, true, Some("v1")).ok();

    assert_eq!(never, Some(json!({ "root": null, "path": "a/b.txt", "size": 12, "overwrite": "never" })));
    assert_eq!(always, Some(json!({ "root": "app:web", "path": "b.txt", "size": 0, "overwrite": "always" })));
    assert_eq!(
        version,
        Some(json!({ "root": "app:web", "path": "b.txt", "size": 5, "overwrite": { "version": "v1" } }))
    );
    assert_eq!(commit_body("ab12".into()).ok(), Some(json!({ "sha256": "ab12" })));
}

#[test]
fn change_bodies_keep_their_wire_form() {
    assert_eq!(
        mkdir_body(Some("app:web"), "a/b", true).ok(),
        Some(json!({ "root": "app:web", "path": "a/b", "parents": true }))
    );
    assert_eq!(mkdir_body(None, "a", false).ok(), Some(json!({ "root": null, "path": "a", "parents": false })));
    assert_eq!(
        from_to_body(Some("app:web"), "a", "b", true).ok(),
        Some(json!({ "root": "app:web", "from": "a", "to": "b", "overwrite": true }))
    );
    assert_eq!(
        from_to_body(None, "a", "b", false).ok(),
        Some(json!({ "root": null, "from": "a", "to": "b", "overwrite": false }))
    );
    assert_eq!(
        delete_body(Some("app:web"), "a", true).ok(),
        Some(json!({ "root": "app:web", "path": "a", "permanent": true }))
    );
    assert_eq!(delete_body(None, "a", false).ok(), Some(json!({ "root": null, "path": "a", "permanent": false })));
    assert_eq!(
        save_body(Some("app:web"), "a.txt", "aGk=".into(), Some("v1")).ok(),
        Some(json!({ "root": "app:web", "path": "a.txt", "content_b64": "aGk=", "version": "v1" }))
    );
    assert_eq!(
        save_body(None, "a.txt", String::new(), None).ok(),
        Some(json!({ "root": null, "path": "a.txt", "content_b64": "", "version": null }))
    );
}

#[test]
fn bulk_bodies_keep_their_wire_form() {
    let all = Recursion { recursive: true, dry_run: true };
    let none = Recursion { recursive: false, dry_run: false };

    assert_eq!(
        chown_body(Some("app:web"), "a", (Some("www-data".into()), Some("adm".into())), all).ok(),
        Some(json!({
            "root": "app:web", "path": "a", "owner": "www-data", "group": "adm", "recursive": true, "dry_run": true,
        }))
    );
    assert_eq!(
        chown_body(None, "a", (None, Some("adm".into())), none).ok(),
        Some(json!({ "root": null, "path": "a", "owner": null, "group": "adm", "recursive": false, "dry_run": false }))
    );
    assert_eq!(
        extract_body(Some("app:web"), "a.zip", "out", true).ok(),
        Some(json!({ "root": "app:web", "archive": "a.zip", "dest": "out", "replace": true }))
    );
    assert_eq!(
        extract_body(None, "a.zip", "out", false).ok(),
        Some(json!({ "root": null, "archive": "a.zip", "dest": "out", "replace": false }))
    );
    assert_eq!(
        bulk_body(Some("app:web"), BulkAction::Move, &["a".into(), "b".into()], Some("c"), true).ok(),
        Some(json!({ "root": "app:web", "action": "move", "paths": ["a", "b"], "to": "c", "overwrite": true }))
    );
    assert_eq!(
        bulk_body(None, BulkAction::Delete, &["a".into()], None, false).ok(),
        Some(json!({ "root": null, "action": "delete", "paths": ["a"], "to": null, "overwrite": false }))
    );
}

#[test]
fn trash_restore_bodies_keep_their_wire_form() {
    assert_eq!(
        restore_body(Some("app:web"), "t1", true).ok(),
        Some(json!({ "root": "app:web", "id": "t1", "overwrite": true }))
    );
    assert_eq!(restore_body(None, "t1", false).ok(), Some(json!({ "root": null, "id": "t1", "overwrite": false })));
}
