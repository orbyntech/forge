use serde_json::json;

use super::*;
use crate::logs::{IngestContext, LogEvent, parse_batch};
use crate::{ServiceId, Timestamp};

/// 2026-10-16T08:30:00Z
const AT: &str = "2026-10-16T08:30:00Z";
const AT_MS: i64 = 1_792_139_400_000;
/// A quarter of an hour after the event.
const UTC: ReaderClock = ReaderClock::utc(Timestamp(AT_MS + 900_000));

fn event() -> LogEvent {
    let body = json!({
        "@t": AT, "@mt": "Payment for {Customer} timed out", "@l": "Error", "@x": "TimeoutException: provider",
        "Customer": "Acme GmbH", "StatusCode": 503, "Ms": 12.5, "Retry": true, "Cached": null, "Code": "500",
        "User": {"Name": "ann", "Roles": ["admin"]}, "k8s.pod": "web-1", "Due": "2026-10-20T00:00:00Z",
        "Big": 9_007_199_254_740_993_i64, "my name": "x", "Path": "/health/live",
    });
    let cx = IngestContext { service_id: ServiceId::new(), server_id: None, node_ts: None, now: Timestamp(0) };

    parse_batch(&body.to_string(), cx).unwrap().remove(0)
}

fn matches(q: &str) -> bool {
    parse(q, UTC).unwrap_or_else(|e| panic!("{q}: {e}")).is_none_or(|e| e.matches(&event()))
}

fn check(yes: &[&str], no: &[&str]) {
    for q in yes {
        assert!(matches(q), "should match: {q}");
    }

    for q in no {
        assert!(!matches(q), "should not match: {q}");
    }
}

#[test]
fn free_text_finds_words_in_any_order_and_quoted_phrases() {
    check(
        &["", "  ", "timed payment", "PROVIDER", "\"timed out\"", "'timed out'", "payment \"timed out\"", "(payment)"],
        &["payment refused", "\"out timed\"", "'payment timed'"],
    );
}

#[test]
fn text_that_only_looks_odd_never_fails() {
    for q in [
        "can't open",
        "a -> b",
        "failed (",
        "\"timed ou",
        "x => y",
        "a == > b",
        "== done",
        "a, b",
        "http://x/y?a=b",
        "5 > 3",
        "50%",
        ")",
    ] {
        assert!(parse(q, UTC).is_ok(), "{q}");
    }

    // A pasted line stays one phrase.
    let line = "word ".repeat(40);
    assert_eq!(parse(&line, UTC).unwrap(), Some(LogExpr::Text(line.trim().to_owned())));
    assert!(matches("\"timed ou"));
}

#[test]
fn the_older_property_filters_still_work() {
    check(
        &["Customer=\"Acme GmbH\" timed", "StatusCode=503", "StatusCode=\"503\"", "Retry=true", "Path=/health/live"],
        &["Customer=acme", "StatusCode=50", "Missing=1", "Customer=\"Acme GmbH\" refused"],
    );
}

#[test]
fn compares_text_numbers_and_dates() {
    check(
        &[
            "Customer = 'Acme GmbH'",
            "Customer != 'Other'",
            "StatusCode >= 500 AND StatusCode < 504",
            "StatusCode = 503.0",
            "Ms > 12",
            "Ms <= '12.5'",
            "Code >= 500",
            "Due >= '2026-10-16'",
            "Due < '2026-10-20 02:00+01:00'",
            "Customer > 'Abc'",
            "Big = 9007199254740993",
            "StatusCode BETWEEN 500 AND 503",
        ],
        &["StatusCode > 503", "Customer > 5", "Due < '2026-10-16'", "Big = 9007199254740992", "Ms > '5e'", "Path > 1"],
    );
}

#[test]
fn nests_with_brackets_and_not() {
    check(
        &[
            "Customer = 'x' OR StatusCode = 503",
            "(Customer = 'x' OR StatusCode = 503) AND Retry = true",
            "NOT (Customer = 'x' AND StatusCode = 503)",
            "not Customer = 'x' and (StatusCode = 1 or Ms = 12.5)",
            "timeout OR Customer = 'x' AND StatusCode = 1",
        ],
        &["(Customer = 'x' OR StatusCode = 503) AND Retry = false", "NOT timed", "Customer = 'x' OR (refused)"],
    );
}

#[test]
fn has_patterns_lists_and_null() {
    check(
        &[
            "Path LIKE '/HEALTH%'",
            "Path NOT LIKE '/api%'",
            "Path LIKE '/health/l_ve'",
            "Customer CONTAINS 'gmbh'",
            "Customer STARTS WITH acme",
            "Path ENDS WITH '/live'",
            "StatusCode IN (500, 503)",
            "Customer NOT IN ('x', 'y')",
            "Cached IS NULL",
            "Missing IS NULL",
            "Missing = null",
            "Customer IS NOT NULL",
        ],
        &["Path LIKE 'health'", "Path LIKE '/health\\%'", "StatusCode IN (1,2)", "Customer IS NULL", "Path LIKE '%\\'"],
    );
}

/// `!=` and `NOT IN` ask for a different value, `NOT (..)` also takes events without one.
#[test]
fn a_missing_property_fails_every_comparison() {
    check(
        &["NOT Missing = 1", "NOT (Missing > 1)"],
        &["Missing != 1", "Missing NOT IN (1)", "Missing NOT LIKE 'x'", "Missing < 1"],
    );
}

#[test]
fn reads_nested_dotted_and_quoted_names() {
    check(
        &[
            "User.Name = 'ann'",
            "k8s.pod = 'web-1'",
            "\"my name\" = 'x'",
            "\"k8s.pod\" = 'web-1'",
            "User CONTAINS admin",
        ],
        &["\"User.Name\" = 'ann'", "User.Missing.Deep = 1"],
    );
}

#[test]
fn has_built_in_names() {
    check(
        &[
            "@Level = 'error'",
            "Level >= warn",
            "@Level IN ('Error', 'Fatal')",
            "@Level LIKE 'err%'",
            "@Message CONTAINS 'acme'",
            "@Exception IS NOT NULL",
            "@Source = 'Ingest'",
            "@Timestamp = '2026-10-16'",
            "@Timestamp >= '2026-10-16 08:30' AND @Timestamp <= '2026-10-16'",
            "@Stack IS NULL",
            "@Properties CONTAINS 'admin'",
        ],
        &["@Level > 'Error'", "@Level != 'Error'", "@Timestamp > '2026-10-16'", "@Container = 'x'", "Service = 'x'"],
    );
    let id = format!("{:08x}", event().event_type);
    check(&[&format!("@EventType = '{id}'")], &["@EventType = 'a1b2c3d4'"]);
}

#[test]
fn an_applications_own_level_name_is_found() {
    let mut e = event();
    e.properties.insert("@l".into(), json!("Audit"));
    let run = |q: &str, e: &LogEvent| parse(q, UTC).unwrap().unwrap().matches(e);

    for q in ["@Level = 'audit'", "Level = 'Audit'", "@Level IN ('Fatal', 'Audit')", "@Level LIKE 'aud%'"] {
        assert!(run(q, &e), "{q}");
        assert!(!run(q, &event()), "{q}: without the name");
    }

    assert!(!run("@Level != 'Audit'", &e));
    assert!(run("@Level != 'Audit'", &event()));
    assert!(run(&format!("@Level = '{}'", e.level), &e), "it still has one of the six levels");
}

/// `Notice` counts as Information, but asking for it finds only that name.
#[test]
fn a_finer_level_is_found_by_its_name() {
    let notice = parse_batch(
        r#"{"@m":"rotated","@l":"Notice"}"#,
        IngestContext { service_id: ServiceId::new(), server_id: None, node_ts: None, now: Timestamp(0) },
    )
    .unwrap()
    .remove(0);
    let run = |q: &str| parse(q, UTC).unwrap().unwrap().matches(&notice);

    for q in ["@Level = 'notice'", "@Level = 'Information'", "@Level >= 'Notice'", "@Level LIKE 'not%'"] {
        assert!(run(q), "{q}");
    }

    for q in ["@Level != 'Notice'", "@Level = 'Alert'", "@Level > 'Notice'"] {
        assert!(!run(q), "{q}");
    }

    check(&["@Level != 'Alert'"], &["@Level = 'Alert'", "@Level = 'Notice'"]);
}

#[test]
fn an_events_own_property_wins_over_the_built_in_name() {
    let mut e = event();
    e.properties.insert("Source".into(), json!("import"));
    let run = |q: &str| parse(q, UTC).unwrap().unwrap().matches(&e);

    assert!(run("Source = 'import'"));
    assert!(!run("Source = 'ingest'"));
    assert!(run("@Source = 'ingest'"));
}

#[test]
fn dates_without_an_offset_are_the_readers() {
    let run =
        |q: &str, utc_offset_min| parse(q, ReaderClock { utc_offset_min, ..UTC }).unwrap().unwrap().matches(&event());

    assert!(run("@Timestamp >= '2026-10-16 08:30'", 0));
    assert!(!run("@Timestamp > '2026-10-16 13:30'", 300), "13:30 at +05:00 is 08:30 UTC");
    assert!(run("@Timestamp >= '2026-10-16 13:30'", 300));
    assert!(run("@Timestamp >= '2026-10-16T08:30Z'", 300));
}

#[test]
fn now_stands_for_the_time_of_the_search() {
    check(
        &[
            "@Timestamp > now() - 1h",
            "@Timestamp>now()-1h",
            "@Timestamp > NOW() - 16m AND StatusCode = 503",
            "(@Timestamp >= now() - 15m)",
            "@Timestamp BETWEEN now() - 1d AND now()",
            "@Timestamp BETWEEN now()-1h30m AND now()-10m",
            "@Timestamp < now()",
            "Due > now()",
            "Due < now() + 1w",
            "NOT @Timestamp > now() - 60s",
        ],
        &["@Timestamp > now() - 14m", "@Timestamp > now()", "Due < now()", "Due < now() + 2d", "Customer > now()"],
    );
    assert_eq!(parse("calls now() twice", UTC).unwrap(), words_of(&["calls", "now()", "twice"]), "text stays text");
}

fn words_of(words: &[&str]) -> Option<LogExpr> {
    Some(LogExpr::All(words.iter().map(|w| LogExpr::Text((*w).to_owned())).collect()))
}

#[test]
fn mistakes_name_their_place() {
    for (q, at, text) in [
        ("Status = ", 9, "expected a value"),
        ("Status =", 9, "expected a value"),
        ("Status = 1 AND", 15, "expected a condition"),
        ("Status = 1 OR OR x", 15, "before this"),
        ("(Status = 1", 1, "no closing )"),
        ("Status = 1)", 11, "no opening ("),
        ("Status = 'x", 10, "no closing '"),
        ("Status IN (1 2)", 14, "expected , or )"),
        ("Status IN (1", 11, "no closing )"),
        ("@Levle = 'Error'", 1, "not a built-in name"),
        ("@Level > 'Audit'", 10, "no place among the levels"),
        ("@Timestamp > 'soon'", 14, "needs a date"),
        ("@Timestamp > now() - soon", 14, "now() - 1h"),
        ("@Timestamp > now() - ", 14, "now() - 1h"),
        ("@Timestamp > now() - 99999999999w", 14, "now() - 1h"),
        ("Path LIKE now()", 11, "BETWEEN"),
        ("Retry > true", 9, "can only be compared"),
        ("a AND ()", 8, "expected a condition"),
        ("Status BETWEEN 1 OR 2", 18, "second value"),
        ("a/b = 1 AND c = 2", 1, "double quotes"),
        ("Status >== 500", 8, "`>==` is not an operator"),
        ("Status===500", 7, "`===` is not an operator"),
        ("Status => 500", 8, "`=>` is not an operator"),
        ("a = 1 AND Status !== 5", 18, "`!==` is not an operator"),
    ] {
        let e = parse(q, UTC).expect_err(q);
        assert_eq!(e.position, at, "{q}: {e}");
        assert!(e.message.contains(text), "{q}: {e}");
        assert!(e.to_string().ends_with(&format!("(character {at})")));
    }
}

#[test]
fn size_and_depth_are_limited() {
    assert!(parse(&"x".repeat(MAX_FILTER_CHARS + 1), UTC).is_err());
    assert!(parse(&vec!["a = 1"; MAX_CONDITIONS + 1].join(" OR "), UTC).is_err());
    assert!(parse(&vec!["a = 1"; MAX_CONDITIONS].join(" OR "), UTC).is_ok());
    assert!(parse(&format!("{}a = 1{}", "(".repeat(30), ")".repeat(30)), UTC).is_err());
    assert!(parse(&format!("{} a = 1", "NOT ".repeat(1000)), UTC).is_err());
}

#[test]
fn names_of_places_are_replaced_by_the_server() {
    let e = event();
    let q = parse("@Service = 'API' OR @Node IN ('lab-a')", UTC).unwrap().unwrap();
    assert!(q.names(PlaceKind::Service) && q.names(PlaceKind::Node) && !q.names(PlaceKind::Project));
    assert!(!q.matches(&e), "an unresolved name matches nothing");

    let resolved = q.resolve_places(&|kind, test| match kind {
        PlaceKind::Service if test.matches(Some("api")) => LogExpr::Services(e.service_id.into_iter().collect()),
        _ => LogExpr::never(),
    });
    assert!(resolved.matches(&e));
}

#[test]
fn lists_properties_with_their_values() {
    let found = facets(&[event(), event()]);
    let get = |n: &str| found.iter().find(|f| f.name == n).unwrap_or_else(|| panic!("{n}"));

    assert_eq!(get("StatusCode").kind, PropertyKind::Number);
    assert_eq!(get("StatusCode").values, [ValueCount { value: "503".into(), count: 2 }]);
    assert_eq!(get("User.Name").values[0].value, "ann");
    assert_eq!(get("User.Roles").kind, PropertyKind::Other);
    assert!(!found.iter().any(|f| f.name == "Cached"), "null values are left out");
}

#[test]
fn a_name_reads_the_value_a_condition_compares() {
    let mut e = event();
    let read = |name: &str, e: &LogEvent| {
        value_of(e, &ValueField::parse(name).unwrap_or_else(|x| panic!("{name}: {x}")).sources).map(|v| v.into_owned())
    };

    assert_eq!(read("Customer", &e).as_deref(), Some("Acme GmbH"));
    assert_eq!(read("StatusCode", &e).as_deref(), Some("503"));
    assert_eq!(read("User.Name", &e).as_deref(), Some("ann"));
    assert_eq!(read("k8s.pod", &e).as_deref(), Some("web-1"));
    assert_eq!(read("my name", &e).as_deref(), Some("x"));
    assert_eq!(read("Cached", &e), None);
    assert_eq!(read("@Level", &e).as_deref(), Some("Error"));
    assert_eq!(read("Source", &e).as_deref(), Some("ingest"), "no property of that name");
    assert_eq!(read("@Service", &e), e.service_id.map(|id| id.to_string()));
    assert_eq!(read("@Node", &e), None);
    e.properties.insert(crate::log_level::SENT_LEVEL.into(), json!("Audit"));
    e.properties.insert("Source".into(), json!("import"));
    assert_eq!(read("Level", &e).as_deref(), Some("Audit"));
    assert_eq!(read("Source", &e).as_deref(), Some("import"));

    assert_eq!(ValueField::parse("@Environment").unwrap().place, Some(PlaceKind::Environment));

    for name in ["", " ", "@Levle", "@Timestamp", "@EventType"] {
        assert!(ValueField::parse(name).is_err(), "{name}");
    }
}
