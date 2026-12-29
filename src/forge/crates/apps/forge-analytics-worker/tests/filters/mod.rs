//! The search language on a real engine: every engine must select exactly
//! the events for which `LogExpr::matches`, the definition, is true.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::analytics::AnalyticsStore;
use forge_core::log_filter::{CountedValue, LogExpr, ReaderClock, ValueCounts, ValueField, parse, value_of};
use forge_core::logs::{IngestContext, LogEvent, LogPage, LogQuery, SearchLimits, parse_batch};
use forge_core::{ServerId, ServiceId, Timestamp};

/// 2026-11-22T10:00:00Z
const NOW: i64 = 1_795_341_600_000;
pub const CLOCK: ReaderClock = ReaderClock::utc(Timestamp(NOW));

const EVENTS: [&str; 14] = [
    r#"{"@t":"2026-11-22T09:00:00Z","@mt":"Payment for {Customer} timed out","@l":"Error","@x":"TimeoutException: slow","Customer":"Acme GmbH","Status":503}"#,
    r#"{"@t":"2026-11-22T09:00:01Z","@mt":"ok","Customer":"acme","Status":"503","Ms":12.5,"Retry":true}"#,
    r#"{"@t":"2026-11-22T09:00:02Z","@mt":"100% of C:\\temp\\x is \"full\"","@l":"Warning","Path":"C:\\temp\\x_1","Status":null}"#,
    r#"{"@t":"2026-11-22T09:00:03Z","@mt":"line one\nline\ttwo","Status":-3,"Path":"/a/b?c=d","Note":""}"#,
    r#"{"@t":"2026-11-22T09:00:04Z","@mt":"GRÜSSE an Zoë","User":{"Name":"Zoë","Roles":["admin","ops"]},"Status":404}"#,
    r#"{"@t":"2026-11-22T09:00:05Z","@mt":"dotted","User.Name":"whole","User":{"Name":"nested"},"Due":"2026-10-16"}"#,
    r#"{"@t":"2026-11-22T09:00:06Z","@mt":"due","Due":"2026-10-16T08:30:00.250Z","Big":9007199254740993}"#,
    r#"{"@t":"2026-11-22T09:00:07Z","@mt":"due","Due":"2026-10-16T10:30:00+02:00","Big":9007199254740992}"#,
    r#"{"@t":"2026-11-22T09:00:08Z","@mt":"due","Due":"2026-10-16 23:59","Status":"n/a","Version":"1.2.10"}"#,
    r#"{"@t":"2026-11-22T09:00:09Z","@mt":"odd","Due":"not a date","Status":"5e2","my \"own\" name":"it's","Source":"import"}"#,
    r#"{"@t":"2026-11-22T09:00:10Z","@mt":"flags","@l":"Fatal","Retry":false,"Ms":0,"Status":"inf","@tr":"0af7651916cd43dd8448eb211c80319c"}"#,
    r#"{"@t":"2026-11-22T09:00:11Z","@mt":"no properties","@l":"Debug"}"#,
    r#"{"@t":"2026-11-22T09:00:12Z","@mt":"signed in","@l":"Audit"}"#,
    r#"{"@t":"2026-11-22T09:00:13Z","@mt":"rotated","@l":"Notice"}"#,
];

const SEARCHES: &[&str] = &[
    "payment",
    "TIMED payment",
    "\"timed out\"",
    "grüsse",
    "zoë",
    "100%",
    "'C:\\temp'",
    "'\"full\"'",
    "'line\ttwo'",
    "Customer = 'acme'",
    "Customer = \"Acme GmbH\"",
    "Customer != 'acme'",
    "NOT Customer = 'acme'",
    "Customer LIKE 'ACME%'",
    "Customer NOT LIKE '%gmbh'",
    "Customer STARTS WITH 'acme'",
    "Customer ENDS WITH gmbh",
    "Customer IS NULL",
    "Customer IS NOT NULL",
    "Status = 503",
    "Status = '503'",
    "Status = 500",
    "Status != 503",
    "Status IN (404, 503, 'n/a')",
    "Status NOT IN (404, 503)",
    "Status >= 404",
    "Status < 0",
    "Status BETWEEN 400 AND 502",
    "Status = null",
    "Status > 'm'",
    "Ms > 12",
    "Ms = 12.50",
    "Ms = 0",
    "Retry = true",
    "Retry != true",
    "Note = ''",
    "Note IS NULL",
    "Path = 'C:\\temp\\x_1'",
    "Path LIKE 'c:\\\\temp%'",
    "Path LIKE '%x\\_1'",
    "Path LIKE '%x_1'",
    "Path LIKE '%\\'",
    "Path CONTAINS '\\TEMP\\'",
    "Path = /a/b?c=d",
    "User.Name = 'Zoë'",
    "User.Name = 'whole'",
    "User.Name = 'nested'",
    "\"User.Name\" = 'Zoë'",
    "User.Name CONTAINS 'ZOË'",
    "User CONTAINS 'admin'",
    "User.Roles CONTAINS ops",
    "User.Missing.Deep = 1",
    "\"my \"\"own\"\" name\" = 'it''s'",
    "Due >= '2026-10-16'",
    "Due > '2026-10-16'",
    "Due < '2026-10-16 08:30:00.250'",
    "Due <= '2026-10-16T08:30:00.250Z'",
    "Due = '2026-10-16'",
    "Due > '2027-01-01'",
    "Big = 9007199254740993",
    "Big = 9007199254740992",
    "Big > 9007199254740000",
    "Version >= '1.2.0'",
    "Version < '1.2.0'",
    "@Level = error",
    "@Level >= 'Warning'",
    "Level < warn",
    "@Level != 'Debug'",
    "@Level = 'audit'",
    "@Level != 'Audit'",
    "@Level = 'Notice'",
    "@Level != 'Notice'",
    "@Level >= 'Notice'",
    "@Level IN ('Audit', 'Fatal')",
    "Level LIKE 'a%'",
    "@Message = 'ok'",
    "@Message LIKE 'line one%two'",
    "@MessageTemplate CONTAINS '{customer}'",
    "@Exception IS NOT NULL",
    "@Exception CONTAINS slow",
    "@TraceId = '0af7651916cd43dd8448eb211c80319c'",
    "@TraceId IS NULL",
    "@Container IS NULL",
    "@Source = 'INGEST'",
    "Source = 'import'",
    "Source = 'ingest'",
    "@Stream = 'stdout'",
    "@Properties CONTAINS 'admin'",
    "@Properties IS NULL",
    "@Timestamp = '2026-11-22'",
    "@Timestamp > '2026-11-22 09:00:05'",
    "@Timestamp <= '2026-11-22T11:00:05+02:00'",
    "@Ingested >= '2026-11-22 10:00'",
    "@Ingested > '2026-11-22'",
    "@Timestamp > now() - 59m55s",
    "@Timestamp BETWEEN now()-1h AND now() - 3595s",
    "@Ingested >= now()",
    "Due < now() - 5w",
    "Status = 503 OR Status = 404",
    "NOT (Status = 503 OR Status = 404)",
    "(Status = 503 OR Ms > 1) AND NOT Customer = 'acme'",
    "payment AND (Status = 1 OR (Customer LIKE 'acme%' AND NOT Status < 500))",
    "due Big > 1",
    "x'; DROP TABLE app_logs; --",
    "\"x'; DROP\" = '); --'",
    "Name = '{f0:String}'",
];

fn query(service: ServiceId, filter: Option<LogExpr>) -> LogQuery {
    LogQuery {
        services: vec![service],
        instances: vec![],
        open_nodes: vec![],
        nodes: vec![],
        container: None,
        stack: None,
        source: None,
        levels: vec![],
        filter,
        from: None,
        to: None,
        page: LogPage::Older(None),
        limit: 100,
        limits: SearchLimits::default(),
    }
}

/// Writes the events, then compares what the engine selects with the definition.
pub async fn suite(store: &dyn AnalyticsStore) {
    let (service, other, node) = (ServiceId::new(), ServiceId::new(), ServerId::new());
    let cx = |service_id, now| IngestContext { service_id, server_id: Some(node), node_ts: None, now: Timestamp(now) };
    let events = parse_batch(&EVENTS.join("\n"), cx(service, NOW)).unwrap();
    store.write_logs(&events).await.unwrap();
    store.write_logs(&parse_batch(&EVENTS.join("\n"), cx(other, NOW)).unwrap()).await.unwrap();
    super::settled(store, &query(service, None), events.len()).await;

    let ids =
        |found: &[LogEvent]| found.iter().map(|e| e.message.clone() + &e.ts.0.to_string()).collect::<BTreeSet<_>>();
    let mut wrong = Vec::new();
    let mut hits = 0;

    for text in SEARCHES {
        let expr = parse(text, CLOCK).unwrap_or_else(|e| panic!("{text}: {e}")).unwrap();
        let want: Vec<LogEvent> = events.iter().filter(|e| expr.matches(e)).cloned().collect();
        hits += usize::from(!want.is_empty());

        match store.query_logs(&query(service, Some(expr))).await {
            Ok(got) if ids(&got) == ids(&want) => {}
            Ok(got) => wrong.push(format!("{text}\n  got  {:?}\n  want {:?}", ids(&got), ids(&want))),
            Err(e) => wrong.push(format!("{text}\n  {e}")),
        }
    }

    assert!(wrong.is_empty(), "{}: {} differ\n{}", store.engine(), wrong.len(), wrong.join("\n"));
    assert!(hits > SEARCHES.len() * 3 / 4, "most searches should find something, only {hits} did");

    // The services and nodes a name stands for, and the chart.
    for (expr, n) in [
        (LogExpr::Services(vec![service]), events.len()),
        (LogExpr::Nodes(vec![ServerId::new()]), 0),
        (LogExpr::Services(vec![other]), 0),
        (LogExpr::Not(Box::new(LogExpr::Any(vec![]))), events.len()),
        (LogExpr::EventType(events[1].event_type), 1),
    ] {
        let found = store.query_logs(&query(service, Some(expr.clone()))).await.unwrap();
        assert_eq!(found.len(), n, "{}: {expr:?}", store.engine());
    }

    let mut q =
        query(service, parse("Status = 503 OR @TraceId IS NOT NULL OR @MessageTemplate = 'odd'", CLOCK).unwrap());
    (q.from, q.to) = (Some(Timestamp(NOW - 3_600_000)), Some(Timestamp(NOW)));
    let total: u64 = store.log_histogram(&q, 60_000).await.unwrap().iter().map(|b| b.count).sum();
    assert_eq!(total, 4, "{}: the chart counts what the search finds", store.engine());
    value_counts(store, service, &events).await;
}

const NAMES: &[&str] = &[
    "Customer",
    "Status",
    "Retry",
    "User.Name",
    "User",
    "Note",
    "Path",
    "Nothing",
    "Source",
    "Level",
    "@Level",
    "@MessageTemplate",
    "@Message",
    "@Exception",
    "@Container",
    "@Service",
    "@Node",
    "my \"own\" name",
];

/// Counting the values of a name gives what counting them one by one gives.
async fn value_counts(store: &dyn AnalyticsStore, service: ServiceId, events: &[LogEvent]) {
    for name in NAMES {
        let sources = ValueField::parse(name).unwrap().sources;

        for (filter, limit) in [("", 50), ("Status IS NOT NULL", 2)] {
            let expr = parse(filter, CLOCK).unwrap();
            let mut counts: BTreeMap<String, u64> = BTreeMap::new();
            let mut want = ValueCounts::default();

            for e in events.iter().filter(|e| expr.as_ref().is_none_or(|x| x.matches(e))) {
                match value_of(e, &sources) {
                    Some(v) => *counts.entry(v.into_owned()).or_default() += 1,
                    None => want.missing += 1,
                }
            }

            (want.events, want.distinct) = (counts.values().sum(), counts.len() as u64);
            want.values = counts.into_iter().map(|(value, count)| CountedValue { value, count }).collect();
            want.values.sort_by_key(|v| std::cmp::Reverse(v.count));
            want.values.truncate(limit as usize);

            let got = store.log_values(&query(service, expr), &sources, limit).await.unwrap();
            assert_eq!(got, want, "{}: {name} where {filter:?}", store.engine());
        }
    }
}
