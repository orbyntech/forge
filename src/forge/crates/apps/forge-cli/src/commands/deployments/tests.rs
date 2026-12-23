use clap::Parser;
use serde_json::json;

use super::*;
use crate::{Cli, Cmd};

fn parse(args: &[&str]) -> std::result::Result<DeploymentsCmd, clap::Error> {
    let mut all = vec!["forge", "deployments"];
    all.extend_from_slice(args);

    Cli::try_parse_from(all).map(|c| match c.cmd {
        Cmd::Deployments(d) => d,
        other => panic!("{other:?}"),
    })
}

#[test]
fn list_takes_scope_filters_and_a_cursor() {
    let cmd = parse(&["list", "--project", "p1", "--environment", "e1", "--since", "7d", "--before", "1700000000000"])
        .unwrap();

    let DeploymentsCmd::List { project, environment, service, since, before, workspace, .. } = cmd else {
        panic!("{cmd:?}")
    };

    assert_eq!((project.as_deref(), environment.as_deref(), service), (Some("p1"), Some("e1"), None));
    assert_eq!((since.as_deref(), before, workspace), (Some("7d"), Some(1_700_000_000_000), None));
    assert!(parse(&["list", "--before", "yesterday"]).is_err(), "the cursor is epoch ms");
}

#[test]
fn stats_buckets_default_to_days() {
    assert!(matches!(parse(&["stats"]).unwrap(), DeploymentsCmd::Stats { bucket: Bucket::Day, .. }));
    assert!(matches!(
        parse(&["stats", "--bucket", "hour"]).unwrap(),
        DeploymentsCmd::Stats { bucket: Bucket::Hour, .. }
    ));
    assert!(parse(&["stats", "--bucket", "week"]).is_err());
}

#[test]
fn queries_name_only_the_flags_given() {
    assert_eq!(query(vec![("project", None), ("service", None)]), "");
    assert_eq!(query(vec![("project", Some("a b".into())), ("since", Some("5".into()))]), "?project=a+b&since=5");
}

#[test]
fn feed_rows_read_well_in_a_table() {
    let mut rows = vec![
        json!({ "service_id": "0123456789", "service_name": "web", "created_at": 0 }),
        json!({ "service_id": "abcdef0123", "service_name": null, "created_at": null }),
        json!({ "service_id": null, "stack_id": "5555555555", "stack_name": "shop", "created_at": 0 }),
        json!({ "service_id": null, "stack_id": "5555555555", "stack_name": null, "created_at": 0 }),
    ];
    feed_rows(&mut rows);
    assert_eq!(rows[0]["target"], "web");
    assert_eq!(rows[0]["created"], "1970-01-01 00:00");
    assert_eq!(rows[1]["target"], "abcdef01 (deleted)");
    assert_eq!(rows[1]["created"], "-");
    assert_eq!(rows[2]["target"], "stack shop");
    assert_eq!(rows[3]["target"], "stack 55555555 (deleted)");
}
