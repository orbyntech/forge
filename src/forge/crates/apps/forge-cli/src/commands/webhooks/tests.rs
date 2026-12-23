use clap::Parser;

use super::*;
use crate::{Cli, Cmd};

fn parse(args: &[&str]) -> std::result::Result<WebhooksCmd, clap::Error> {
    Cli::try_parse_from(args).map(|c| match c.cmd {
        Cmd::Webhooks(w) => w,
        other => panic!("{other:?}"),
    })
}

#[test]
fn the_target_is_exactly_one_of_service_and_stack() {
    let Ok(WebhooksCmd::Create { flags, .. }) = parse(&["forge", "webhooks", "create", "ci", "--service", "web"])
    else {
        panic!("--service alone")
    };

    assert_eq!((flags.service.as_deref(), flags.stack.as_deref()), (Some("web"), None));

    let Ok(WebhooksCmd::Update { flags, .. }) = parse(&["forge", "webhooks", "update", "ci", "ci", "--stack", "s-1"])
    else {
        panic!("--stack alone")
    };

    assert_eq!((flags.service.as_deref(), flags.stack.as_deref()), (None, Some("s-1")));

    let both = parse(&["forge", "webhooks", "create", "ci", "--service", "web", "--stack", "s-1"]);
    assert_eq!(both.err().map(|e| e.kind()), Some(clap::error::ErrorKind::ArgumentConflict));

    let neither = parse(&["forge", "webhooks", "create", "ci"]);
    assert_eq!(neither.err().map(|e| e.kind()), Some(clap::error::ErrorKind::MissingRequiredArgument));
}

#[test]
fn run_as_takes_an_account_or_new() {
    let Ok(WebhooksCmd::Create { flags, .. }) =
        parse(&["forge", "webhooks", "create", "ci", "--stack", "s-1", "--run-as", "new"])
    else {
        panic!("--run-as new")
    };

    assert_eq!((flags.run_as.as_deref(), flags.signature), (Some("new"), Signature::None));
}

#[test]
fn delete_still_accepts_yes() {
    assert!(matches!(
        parse(&["forge", "webhooks", "delete", "ci", "--yes"]),
        Ok(WebhooksCmd::Delete { yes: true, .. })
    ));
}
