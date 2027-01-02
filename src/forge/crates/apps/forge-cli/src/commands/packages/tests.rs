//! Tests for the packages commands.

use serde_json::json;

use crate::out::{self};

use super::*;

mod package_tests {
    use super::*;

    #[test]
    fn only_a_row_with_a_newer_build_is_an_update() {
        assert!(has_update(&json!({ "installed": "1.27.4-1", "candidate": "1.28.0-1", "kind": "minor" })));
        assert!(!has_update(&json!({ "installed": "1.28.0-1", "candidate": "1.28.0-1", "kind": null })));
    }

    /// Issue #64: the lifecycle status has its own column next to the service state.
    #[test]
    fn installed_packages_show_status_and_state() {
        let mut row = json!({ "id": "i1", "package": "docker", "node": "lab-c", "version": "stable",
                              "status": "installed", "state": "running", "update_policy": "notify" });
        show_exact_version(&mut row);
        assert_eq!(row["version"], "stable", "until the node reports one");
        row["versions"] = json!({ "running": "29.10.2", "installed": "5:29.10.2-1~ubuntu.24.04~noble" });
        show_exact_version(&mut row);
        assert_eq!(row["version"], "29.10.2 (stable)");
        row["version"] = json!("stable");
        let rows = vec![row];
        let text = out::table(&rows, INSTALLED_COLS);
        let mut lines = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>());
        assert_eq!(lines.next(), Some(vec!["ID", "PACKAGE", "NODE", "VERSION", "STATUS", "STATE", "POLICY"]));
        assert_eq!(lines.next(), Some(vec!["i1", "docker", "lab-c", "stable", "installed", "running", "notify"]));
    }
}

mod body_tests {
    use serde_json::json;

    use super::super::{action_body, policy_body, update_body};

    #[test]
    fn package_bodies_keep_their_wire_form() {
        assert_eq!(update_body("27.3.1-1".into(), false).ok(), Some(json!({ "build": "27.3.1-1" })));
        assert_eq!(policy_body("auto_patch".into()).ok(), Some(json!({ "update_policy": "auto_patch" })));
        assert_eq!(action_body("restart".into()).ok(), Some(json!({ "action": "restart" })));
    }
}

mod install_tests {
    use clap::Parser;
    use serde_json::json;

    use super::super::{PackagesCmd, default_version, install_body};
    use crate::support::container::pairs;
    use crate::{Cli, Cmd};

    const NODE: &str = "01900000-0000-7000-8000-000000000006";

    fn parse(args: &[&str]) -> Result<PackagesCmd, clap::Error> {
        match Cli::try_parse_from(args)?.cmd {
            Cmd::Packages(c) => Ok(c),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn install_takes_flags_or_a_file_but_not_both() {
        let flags = ["forge", "packages", "install", "--package", "nginx", "--node", "lab-b", "--node", "lab-c"];

        let Ok(PackagesCmd::Install { file, package_flag, nodes, version, params, package: None }) = parse(&flags)
        else {
            panic!("install")
        };

        assert_eq!((file, package_flag.as_deref(), version), (None, Some("nginx"), None));
        assert_eq!((nodes, params), (vec!["lab-b".to_owned(), "lab-c".to_owned()], Vec::<String>::new()));
        assert!(parse(&["forge", "packages", "install", "--file", "i.json"]).is_ok());
        assert!(parse(&["forge", "packages", "install", "--file", "i.json", "--package", "nginx"]).is_err());
        assert!(parse(&["forge", "packages", "install", "--package", "nginx"]).is_err());
        assert!(parse(&["forge", "packages", "install"]).is_err());
    }

    #[test]
    fn install_body_from_flags_keeps_the_wire_form() {
        let params = pairs(&["port=8080".into(), "args=a=b".into()], "--param").unwrap();
        let body = install_body("nginx".into(), "stable".into(), params, &[NODE.into()]).unwrap();

        assert_eq!(
            body,
            json!({ "package": "nginx", "version": "stable", "params": { "args": "a=b", "port": "8080" }, "server_ids": [NODE] })
        );
        assert!(pairs(&["novalue".into()], "--param").is_err());
        assert!(pairs(&["=x".into()], "--param").is_err());
    }

    #[test]
    fn the_default_version_is_the_first_in_the_catalog() {
        let catalog =
            json!({ "packages": [{ "id": "php", "versions": ["8.4", "8.3"] }, { "id": "none", "versions": [] }] });

        assert_eq!(default_version(&catalog, "php").ok(), Some("8.4".into()));
        assert!(default_version(&catalog, "none").is_err());
        assert!(default_version(&catalog, "missing").is_err());
    }
}
