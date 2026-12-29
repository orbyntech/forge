use std::sync::atomic::{AtomicU32, Ordering};

use forge_core::ServerId;
use forge_core::analytics::{ContainerHistory, Histogram, LogPurge, NodeHistory, NodeReport};
use forge_core::log_filter::{ValueCounts, ValueSource};
use forge_core::logs::{IngestContext, SearchLimits, parse_batch};

use super::*;

/// 2026-10-16T08:30:00Z
const T0: i64 = 1_792_139_400_000;

/// Holds events, newest first, and answers `busy` times that it is busy.
#[derive(Debug, Default)]
struct Reader {
    events: Vec<LogEvent>,
    busy: AtomicU32,
    calls: AtomicU32,
    /// Fails from this call on (0: never).
    fail_from: u32,
}

#[async_trait::async_trait]
impl AnalyticsReader for Reader {
    async fn node_history(&self, _: ServerId, _: i64, _: i64) -> Result<NodeHistory, AnalyticsError> {
        Err(AnalyticsError::Off)
    }

    async fn node_report(&self, _: ServerId, _: i64, _: i64) -> Result<NodeReport, AnalyticsError> {
        Err(AnalyticsError::Off)
    }

    async fn container_history(
        &self,
        _: ServerId,
        _: Option<String>,
        _: (i64, i64),
        _: u32,
    ) -> Result<ContainerHistory, AnalyticsError> {
        Err(AnalyticsError::Off)
    }

    async fn query_logs(&self, q: &LogQuery) -> Result<Vec<LogEvent>, AnalyticsError> {
        if self.busy.load(Ordering::Acquire) > 0 {
            self.busy.fetch_sub(1, Ordering::AcqRel);
            return Err(AnalyticsError::SearchBusy);
        }

        let call = self.calls.fetch_add(1, Ordering::AcqRel) + 1;

        if self.fail_from > 0 && call >= self.fail_from {
            return Err(AnalyticsError::WorkerDown);
        }

        let LogPage::Older(before) = q.page else { return Err(AnalyticsError::Off) };
        let older =
            |e: &&LogEvent| before.is_none_or(|c| (e.ts.0, e.id) < (c.ts, c.id)) && q.to.is_none_or(|to| e.ts.0 < to.0);

        Ok(self.events.iter().filter(older).take(q.limit as usize).cloned().collect())
    }

    async fn log_histogram(&self, _: &LogQuery) -> Result<Histogram, AnalyticsError> {
        Err(AnalyticsError::Off)
    }

    async fn log_values(&self, _: &LogQuery, _: &[ValueSource], _: u32) -> Result<ValueCounts, AnalyticsError> {
        Err(AnalyticsError::Off)
    }

    async fn purge_logs(&self, _: LogPurge) -> Result<u64, AnalyticsError> {
        Err(AnalyticsError::Off)
    }
}

/// `n` events, three to a millisecond, newest first.
fn events(n: i64) -> Vec<LogEvent> {
    let cx = IngestContext { service_id: ServiceId::new(), server_id: None, node_ts: None, now: Timestamp(T0) };
    let body: String = (0..n).map(|i| format!("{{\"@m\":\"event {i}\",\"N\":{i}}}\n")).collect();
    let mut all = parse_batch(&body, cx).unwrap();

    for (i, e) in (0_i64..).zip(&mut all) {
        e.ts = Timestamp(T0 + i / 3);
    }

    all.sort_by_key(|e| std::cmp::Reverse((e.ts, e.id)));

    all
}

fn export(reader: Reader, format: LogFileFormat, limit: u32) -> LogExport {
    let query = LogQuery {
        services: Vec::new(),
        instances: Vec::new(),
        open_nodes: Vec::new(),
        nodes: Vec::new(),
        container: None,
        stack: None,
        source: None,
        levels: Vec::new(),
        filter: None,
        from: None,
        to: None,
        page: LogPage::Older(None),
        limit: 1,
        limits: SearchLimits::default(),
    };

    LogExport::new(Arc::new(reader), query, ExportNames::new(HashMap::new(), Places::default()), format, limit)
}

async fn whole(mut export: LogExport) -> String {
    let mut out = String::new();

    while let Some(chunk) = export.next_chunk().await.unwrap() {
        out.push_str(&chunk);
    }

    out
}

#[tokio::test(start_paused = true)]
async fn an_export_holds_every_event_once_and_waits_for_a_slot() {
    let all = events(1_234);
    let want: Vec<String> = all.iter().map(|e| e.id.to_string()).collect();
    let reader = Reader { events: all, busy: AtomicU32::new(3), ..Reader::default() };
    let text = whole(export(reader, LogFileFormat::Ndjson, MAX_EXPORT_EVENTS)).await;
    let ids: Vec<String> = text
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, want);

    let text = whole(export(Reader { events: events(1_234), ..Reader::default() }, LogFileFormat::Csv, 700)).await;
    assert_eq!(text.lines().count(), 701, "the header and the newest 700");
    assert!(text.lines().nth(1).unwrap().contains("event 123"), "newest first");

    let empty = whole(export(Reader::default(), LogFileFormat::Csv, 10)).await;
    assert_eq!(empty, format!("\u{feff}{CSV_HEADER}\n"), "Excel needs the byte order mark");
    assert_eq!(whole(export(Reader::default(), LogFileFormat::Ndjson, 10)).await, "");
}

#[tokio::test(start_paused = true)]
async fn an_export_that_fails_says_so_and_ends() {
    let mut export = export(Reader { events: events(900), fail_from: 2, ..Reader::default() }, LogFileFormat::Csv, 900);
    assert!(export.next_chunk().await.unwrap().is_some());
    assert!(matches!(export.next_chunk().await, Err(AnalyticsError::WorkerDown)));
    assert_eq!(export.next_chunk().await.unwrap(), None);

    let always_busy = Reader { busy: AtomicU32::new(u32::MAX), ..Reader::default() };
    let mut export = super::tests::export(always_busy, LogFileFormat::Csv, 5);
    assert!(matches!(export.next_chunk().await, Err(AnalyticsError::SearchBusy)));
}

#[test]
fn a_page_holds_more_small_events_and_fewer_large_ones() {
    assert_eq!(next_page(500, 500 * 900), 4_660);
    assert_eq!(next_page(500, 500 * 100), MAX_PAGE_EVENTS);
    assert_eq!(next_page(500, 500 * 60_000), 69);
    assert_eq!(next_page(10, 10 * 1_000_000), MIN_PAGE);
}

#[test]
fn csv_lines_have_every_column_and_no_formulas() {
    let cx = IngestContext { service_id: ServiceId::new(), server_id: None, node_ts: None, now: Timestamp(T0) };
    let body = r#"{"@t":"2026-10-16T08:30:00.250Z","@m":"=cmd|' /C calc'!A0, \"x\"","@l":"Audit","A":"b,c"}"#;
    let e = parse_batch(body, cx).unwrap().remove(0);
    let row = ExportedEvent {
        event: LogEventView::new(e, &HashMap::new(), &HashMap::new()),
        environment: Some("production".into()),
        project: None,
    };
    let line = csv_line(&row);

    assert!(line.starts_with("2026-10-16 08:30:00.250,Audit,,production,,,ingest,,,"), "{line}");
    assert!(line.contains(r#","'=cmd|' /C calc'!A0, ""x""","#), "{line}");
    assert!(line.ends_with(r#","{""A"":""b,c""}""#), "{line}");
    assert!(!line.contains("@l"), "the level is a column: {line}");
}
