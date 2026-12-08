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
