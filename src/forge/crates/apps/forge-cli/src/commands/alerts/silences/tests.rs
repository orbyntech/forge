//! Tests for the silence commands.

use clap::Parser;
use forge_core::Timestamp;

use super::bodies::{extend_body, silence_body};
use super::views::{row_of, severity_text};
use super::*;
use crate::commands::alerts::AlertsCmd;
use crate::commands::alerts::notify::Severity;
use crate::{Cli, Cmd};

fn parse(args: &[&str]) -> std::result::Result<SilencesCmd, clap::Error> {
    let mut all = vec!["forge", "alerts", "silences"];
    all.extend_from_slice(args);

    Cli::try_parse_from(all).map(|c| match c.cmd {
        Cmd::Alerts(AlertsCmd::Silences(s)) => s,
        other => panic!("{other:?}"),
    })
}

fn create(args: &[&str]) -> CreateFlags {
    let mut all = vec!["create"];
    all.extend_from_slice(args);

    match parse(&all) {
        Ok(SilencesCmd::Create { flags }) => flags,
        other => panic!("{other:?}"),
    }
}

#[test]
fn times_parse_as_rfc3339_or_epoch_ms() {
    assert_eq!(parse_time("t", "1763600000000").ok(), Some(1_763_600_000_000));
    assert_eq!(parse_time("t", "2026-11-20T02:00:00Z").ok(), Some(1_795_140_000_000));
    assert_eq!(parse_time("t", "2026-11-20T04:00+02:00").ok(), Some(1_795_140_000_000));
    assert_eq!(parse_time("t", "2026-11-20T02:00:00.250Z").ok(), Some(1_795_140_000_250));

    for bad in ["tomorrow", "2026-13-01T00:00Z", "2026-11-20T02:00", "2026-11-20", ""] {
        assert!(parse_time("t", bad).is_err(), "{bad}");
    }
}

#[test]
fn durations_are_seconds() {
    assert_eq!(parse_duration("by", "2h").ok(), Some(7200));
    assert_eq!(parse_duration("by", "1h30m").ok(), Some(5400));
    assert!(parse_duration("by", "never").is_err());
    assert!(parse_duration("by", "5x").is_err());
}

#[test]
fn create_needs_one_scope_one_end_and_a_reason() {
    assert!(parse(&["create", "--duration", "1h", "--reason", "x"]).is_err());
    assert!(parse(&["create", "--workspace-wide", "--reason", "x"]).is_err());
    assert!(parse(&["create", "--workspace-wide", "--duration", "1h"]).is_err());
    assert!(parse(&["create", "--workspace-wide", "--node", "a", "--duration", "1h", "--reason", "x"]).is_err());
    assert!(parse(&["create", "--service", "a", "--duration", "1h", "--ends-at", "1", "--reason", "x"]).is_err());
}

#[test]
fn a_body_is_built_from_the_flags() {
    let f = create(&[
        "--node",
        "n1",
        "--node",
        "n2",
        "--node",
        "n1",
        "--rule",
        "r1",
        "--min-severity",
        "major",
        "--starts-at",
        "2026-11-20T02:00:00Z",
        "--duration",
        "2h",
        "--reason",
        " Kernel patching ",
    ]);
    let b = silence_body(&f, vec!["id1".into(), "id2".into(), "id1".into()]).unwrap_or_else(|e| panic!("{e}"));
    let v = serde_json::to_value(&b).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        v,
        serde_json::json!({
            "scope": {"kind": "servers", "ids": ["id1", "id2"]},
            "rules": ["r1"],
            "min_severity": "major",
            "starts_at": 1_795_140_000_000_i64,
            "duration_secs": 7200,
            "reason": "Kernel patching",
        })
    );
    let w = silence_body(&create(&["--workspace-wide", "--ends-at", "5", "--reason", "x"]), vec![])
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        serde_json::to_value(&w).unwrap_or_else(|e| panic!("{e}"))["scope"],
        serde_json::json!({"kind": "workspace"})
    );
    assert_eq!(w.ends_at, Some(5));
    let bad = create(&[
        "--cluster",
        "c",
        "--min-severity",
        "critical",
        "--max-severity",
        "info",
        "--duration",
        "1h",
        "--reason",
        "x",
    ]);
    assert!(silence_body(&bad, vec![]).is_err());
    assert!(silence_body(&create(&["--environment", "n", "--duration", "1h", "--reason", " "]), vec![]).is_err());
}

#[test]
fn extend_takes_by_or_until() {
    let f = |args: &[&str]| {
        let mut all = vec!["extend", "s1"];
        all.extend_from_slice(args);
        parse(&all)
    };
    assert!(f(&[]).is_err());
    assert!(f(&["--by", "1h", "--until", "5"]).is_err());
    let Ok(SilencesCmd::Extend { flags, .. }) = f(&["--by", "30m"]) else { panic!() };
    assert_eq!(
        serde_json::to_value(extend_body(&flags).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}")),
        serde_json::json!({"extend_secs": 1800})
    );
    let Ok(SilencesCmd::Extend { flags, .. }) = f(&["--until", "2026-11-20T02:00:00Z"]) else { panic!() };
    assert_eq!(extend_body(&flags).unwrap_or_else(|e| panic!("{e}")).ends_at, Some(Timestamp(1_795_140_000_000)));
}

#[test]
fn an_extension_until_a_time_sends_only_the_new_end() {
    let Ok(SilencesCmd::Extend { flags, .. }) = parse(&["extend", "s1", "--until", "2026-11-20T02:00:00Z"]) else {
        panic!()
    };

    let body = extend_body(&flags).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        serde_json::to_value(body).unwrap_or_else(|e| panic!("{e}")),
        serde_json::json!({"ends_at": 1_795_140_000_000_i64})
    );
}

#[test]
fn list_and_end_parse() {
    assert!(matches!(
        parse(&["list", "--state", "active", "--limit", "10"]),
        Ok(SilencesCmd::List { state: Some(State::Active), .. })
    ));
    assert!(parse(&["list", "--state", "paused"]).is_err());
    assert!(matches!(parse(&["end", "s1", "--yes"]), Ok(SilencesCmd::End { yes: true, .. })));
}

#[test]
fn rows_describe_scope_and_severity() {
    let v = serde_json::json!({
        "id": "s1", "workspace_id": "w", "state": "scheduled",
        "scope": {"kind": "services", "ids": ["a1", "a2"]},
        "rules": [], "max_severity": "warning",
        "starts_at": 1, "ends_at": 2, "reason": "r",
        "created_by": {"type": "user", "id": "u"}, "created_at": 1, "updated_at": 1,
    });
    let r = row_of(&v).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((r.state, r.scope.as_str(), r.rules.as_str()), ("scheduled", "apps a1, a2", "all"));
    assert_eq!(r.severity, "warning and milder");
    assert_eq!(severity_text(Some(Severity::Major), Some(Severity::Critical)), "major to critical");
}
