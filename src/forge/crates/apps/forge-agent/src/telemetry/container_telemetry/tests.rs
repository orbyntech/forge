use std::collections::{BTreeMap, HashMap};

use super::demux::MAX_PARTIAL;
use super::*;

fn frame(stream: u8, data: &[u8]) -> Vec<u8> {
    let mut f = vec![stream, 0, 0, 0];
    f.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
    f.extend_from_slice(data);

    f
}

fn meta(id: &str) -> Meta {
    Meta { id: id.into(), name: format!("{id}-name"), image: "img".into(), labels: Labels::default() }
}

fn line(id: &str, ts_ns: i64) -> Line {
    Line { container: meta(id), stream: Stream::Stdout, ts_ns, line: format!("line {ts_ns}") }
}

#[test]
fn demultiplexes_frames_split_anywhere() {
    let mut raw = frame(1, b"2024-05-01T10:00:00.5Z out one\n2024-05-01T10:00:01Z out ");
    raw.extend(frame(2, b"2024-05-01T10:00:02Z err\n"));
    raw.extend(frame(1, b"two\n"));

    // Fed one byte at a time, the result is the same.
    let mut d = Demux::new(false);
    let mut got = Vec::new();

    for b in &raw {
        got.extend(d.push(std::slice::from_ref(b)));
    }

    let text: Vec<(Stream, String)> = got.into_iter().map(|(s, l)| (s, String::from_utf8(l).unwrap())).collect();
    assert_eq!(
        text,
        vec![
            (Stream::Stdout, "2024-05-01T10:00:00.5Z out one".to_owned()),
            (Stream::Stderr, "2024-05-01T10:00:02Z err".to_owned()),
            (Stream::Stdout, "2024-05-01T10:00:01Z out two".to_owned()),
        ],
        "stdout's partial line waits for its end; stderr is separate"
    );
}

#[test]
fn tty_output_is_stdout_and_long_lines_are_cut() {
    let mut d = Demux::new(true);
    let got = d.push(b"2024-05-01T10:00:00Z a\r\nb");
    assert_eq!(got.len(), 1);
    assert_eq!(split_timestamp(&got[0].1).unwrap().1, "a");
    let long = vec![b'x'; MAX_PARTIAL + 10];
    let got = Demux::new(true).push(&long);
    assert_eq!(got.len(), 1, "an endless line is flushed");
    assert!(got[0].1.len() <= MAX_PARTIAL + 10);
}

#[test]
fn parses_docker_timestamps() {
    assert_eq!(parse_ts_ns("1970-01-01T00:00:01Z"), Some(1_000_000_000));
    assert_eq!(parse_ts_ns("1970-01-01T00:00:01.000000002Z"), Some(1_000_000_002));
    assert_eq!(parse_ts_ns("1970-01-01T00:00:01.5Z"), Some(1_500_000_000));
    assert_eq!(parse_ts_ns("nope"), None);
    assert_eq!(split_timestamp(b"1970-01-01T00:00:02Z hello world").unwrap(), (2_000_000_000, "hello world".into()));
    assert!(split_timestamp(b"no timestamp").is_none());
}

#[test]
fn excludes_by_name_or_label() {
    let labels: HashMap<String, String> = [("tier".to_owned(), "db".to_owned())].into();
    assert!(excluded("pg", &labels, &["pg".into()]));
    assert!(excluded("x", &labels, &["tier=db".into()]));
    assert!(!excluded("x", &labels, &["tier=web".into(), "pg".into()]));
}

#[test]
fn logs_are_collected_only_for_listed_services() {
    let none = BTreeMap::new();
    let all = log_apps(None, &none);
    assert!(logs_wanted("prod/api", &all) && logs_wanted("", &all), "no list: everything");

    let adopted: BTreeMap<String, String> = [("postgres".to_owned(), "prod/db".to_owned())].into();
    let list = ["prod/api".to_owned(), "prod/db".to_owned(), String::new()];
    let some = log_apps(Some(&list), &adopted);
    assert!(logs_wanted("prod/api", &some));
    assert!(!logs_wanted("prod/web", &some), "not marked");
    assert!(!logs_wanted("", &some), "not a Forge service; the empty entry was dropped");
    assert!(!logs_wanted("prod/api", &log_apps(Some(&[]), &none)), "empty list: nothing");
    assert_eq!(adopted_app("postgres", &some), Some("prod/db"));
    assert_eq!(adopted_app("redis", &some), None);
}

#[test]
fn a_batch_is_resent_until_acknowledged_and_only_then_moves_the_cursor() {
    let mut b = Buffer::new(Cursors::default());
    assert!(b.push(line("c1", 10)));
    assert!(b.push(line("c1", 20)));
    let (first, changed) = b.take(0, 100);
    let first = first.unwrap();
    assert_eq!((first.seq, first.lines.len(), changed), (1, 2, false));
    assert!(b.committed().0.is_empty(), "nothing is committed before the ack");

    // No ack (heartbeat failed): the same batch again.
    b.push(line("c1", 30));
    assert_eq!(b.take(0, 100).0.unwrap(), first);

    // A wrong ack changes nothing.
    assert_eq!(b.take(99, 100).0.unwrap(), first);
    let (next, changed) = b.take(1, 100);
    assert!(changed);
    assert_eq!(b.committed().0["c1"], 20);
    let next = next.unwrap();
    assert_eq!((next.seq, next.lines.len()), (2, 1));
    assert_eq!(next.lines[0].ts_ns, 30);
}

#[test]
fn resumes_after_a_restart_without_drops_or_duplicates() {
    // Run 1 stores up to 20; 30 was read but never acknowledged.
    let mut run1 = Buffer::new(Cursors::default());

    for t in [10, 20] {
        run1.push(line("c1", t));
    }

    run1.take(0, 100);
    run1.take(1, 100);
    run1.push(line("c1", 30));
    let saved = serde_json::to_vec(run1.committed()).unwrap();

    // Run 2 starts from the saved cursors and re-reads from `since`.
    let mut run2 = Buffer::new(serde_json::from_slice(&saved).unwrap());
    assert_eq!(run2.resume_after("c1"), Some(20));
    let taken: Vec<bool> = [10, 20, 30, 40].iter().map(|t| run2.push(line("c1", *t))).collect();
    assert_eq!(taken, vec![false, false, true, true], "stored lines are skipped, the rest kept");
    let batch = run2.take(0, 100).0.unwrap();
    assert_eq!(batch.lines.iter().map(|l| l.ts_ns).collect::<Vec<_>>(), vec![30, 40]);

    // A follower restarted in the same run skips what it already read.
    assert_eq!(run2.resume_after("c1"), Some(40));
    assert!(!run2.push(line("c1", 40)));
}

#[test]
fn the_buffer_is_bounded_and_counts_drops() {
    let mut b = Buffer::new(Cursors::default());

    for t in 0..i64::try_from(MAX_BUFFER_LINES).unwrap() + 5 {
        b.push(line("c1", t + 1));
    }

    let batch = b.take(0, forge_proto::messages::MAX_CONTAINER_LOG_LINES).0.unwrap();
    assert_eq!(batch.dropped, 5);
    assert_eq!(batch.lines.len(), forge_proto::messages::MAX_CONTAINER_LOG_LINES);
    assert_eq!(batch.lines[0].ts_ns, 6, "the oldest went first");
    let rows: Vec<_> = rows::lines(&batch).collect();
    assert_eq!(rows.len(), forge_proto::messages::MAX_CONTAINER_LOG_LINES);

    match &rows[0] {
        forge_core::spool::Row::ContainerLog(l) => assert_eq!(l.ts, 0, "nanoseconds become milliseconds"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cursors_are_bounded_and_forgotten() {
    let mut c = Cursors::default();
    c.advance("a", 5);
    c.advance("a", 3);
    assert_eq!(c.0["a"], 5, "never back");

    for i in 0..MAX_CURSORS + 3 {
        c.advance(&format!("k{i}"), i64::try_from(i).unwrap() + 10);
    }

    assert_eq!(c.0.len(), MAX_CURSORS);
    assert!(!c.0.contains_key("a"), "the oldest position went first");
    let mut b = Buffer::new(c);
    assert!(b.forget("k100"));
    assert_eq!(b.resume_after("k100"), None);
}

#[test]
fn disabling_drops_what_is_buffered() {
    let mut b = Buffer::new(Cursors::default());
    b.push(line("c1", 1));
    b.take(0, 10);
    b.clear();
    assert_eq!(b.take(1, 10).0, None, "the pending batch is gone; the ack is moot");
}

#[test]
fn requests_are_bounded() {
    let ok =
        TelemetryRequest { enabled: true, exclude: vec!["a".into()], log_apps: None, adopted: BTreeMap::new(), ack: 0 };
    assert!(ok.validate().is_ok());
    let many = TelemetryRequest { exclude: (0..65).map(|i| format!("c{i}")).collect(), ..ok.clone() };
    assert!(many.validate().is_err());
    let empty = TelemetryRequest { exclude: vec![String::new()], ..ok };
    assert!(empty.validate().is_err());
}

/// The refusals of a telemetry poll, with the kind the agent reports.
#[test]
fn request_refusals_are_pinned() {
    use crate::error::seen;

    let ok =
        TelemetryRequest { enabled: true, exclude: vec!["a".into()], log_apps: None, adopted: BTreeMap::new(), ack: 0 };
    let many = TelemetryRequest { exclude: (0..65).map(|i| format!("c{i}")).collect(), ..ok.clone() };
    assert_eq!(seen(many.validate().unwrap_err()), ("Invalid", "at most 64 exclude entries".to_owned()));

    let long = TelemetryRequest { exclude: vec!["x".repeat(257)], ..ok.clone() };
    let empty = TelemetryRequest { exclude: vec![String::new()], ..ok };

    for bad in [long, empty] {
        assert_eq!(seen(bad.validate().unwrap_err()), ("Invalid", "an exclude entry is 1 to 256 bytes".to_owned()));
    }
}
