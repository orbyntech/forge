use std::io::Write;
use std::sync::{Arc, Mutex};

use forge_core::analytics_sql::SqlRequest;
use forge_core::logs::SearchLimits;
use forge_core::{ManualClock, Timestamp};

use super::*;

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl Write for Lines {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);

        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What `work` logs.
async fn logged(work: impl Future<Output = ()>) -> String {
    let lines = Lines::default();
    let writer = lines.clone();
    let sub = tracing_subscriber::fmt().with_ansi(false).with_writer(move || writer.clone()).finish();
    let guard = tracing::subscriber::set_default(sub);
    work.await;
    drop(guard);

    String::from_utf8(lines.0.lock().unwrap().clone()).unwrap()
}

fn sql() -> Request {
    Request::RunSql(SqlRequest {
        sql: "SELECT secret_word".into(),
        limit: 1,
        confirm: false,
        limits: SearchLimits::default(),
    })
}

#[tokio::test]
async fn only_expensive_work_is_logged_and_never_its_text() {
    let clock = ManualClock::new(Timestamp(0));
    let quick = Cost::of(&clock, &sql()).await.unwrap();
    assert_eq!(logged(quick.answered(&Ok(Reply::Ok))).await, "");

    let slow = Cost::of(&clock, &sql()).await.unwrap();
    clock.advance(std::time::Duration::from_millis(2_345));
    let reason = "syntax error near secret_word".to_owned();
    let line = logged(slow.answered(&Err(forge_analytics_proto::WorkerError::Unavailable { reason }))).await;
    assert!(line.contains("expensive analytics query") && line.contains("kind=\"sql\""), "{line}");
    assert!(line.contains("ms=2345") && line.contains("failed=true"), "{line}");
    assert!(!line.contains("secret_word"), "{line}");
}

#[tokio::test]
async fn growth_is_logged_where_memory_can_be_read() {
    let Some(now) = memory_mib().await else { return };
    let clock = ManualClock::new(Timestamp(0));
    let grown = Cost { before: Some(0), ..Cost::start(&clock, "log_search").await };
    let line = logged(grown.done(Some(7), false)).await;
    assert_eq!(line.contains("rows=7"), now >= GREW_MIB, "{now}: {line}");

    assert!(grew(Some(100), Some(164)) && !grew(Some(100), Some(163)) && !grew(None, Some(900)));
}

#[test]
fn requests_that_read_much_have_a_name() {
    let day = 24 * HOUR_MS;
    let history = Request::NodeHistory { server: forge_core::ServerId::new(), from: 0, to: day };
    assert_eq!(describe(&history), Some(("node_history", Some(24))));
    assert_eq!(describe(&sql()), Some(("sql", None)));
    assert_eq!(describe(&Request::Ping), None);
    let ingest = Request::Telemetry { server: forge_core::ServerId::new(), now: Timestamp(0), metrics_len: 0 };
    assert_eq!(describe(&ingest), None);
}
