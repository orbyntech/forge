use std::sync::Mutex;

use forge_core::analytics::{ContainerHistory, Histogram, LogPurge, NodeHistory, NodeReport};
use forge_core::log_filter::{ValueCounts, ValueSource, facets};
use forge_core::logs::{IngestContext, SearchLimits, parse_batch};
use forge_core::{ServerId, Timestamp};

use super::*;

/// Holds events, newest first, and keeps the services of each query.
#[derive(Debug, Default)]
struct Reader {
    events: Vec<LogEvent>,
    asked: Mutex<Vec<usize>>,
    /// Answers only this many queries.
    answers: usize,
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
        let mut asked = self.asked.lock().unwrap();

        if asked.len() >= self.answers {
            return Err(AnalyticsError::SearchBusy);
        }

        asked.push(q.services.len());
        let mine = |e: &&LogEvent| e.service_id.is_some_and(|id| q.services.contains(&id));

        Ok(self.events.iter().filter(mine).take(q.limit as usize).cloned().collect())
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

fn events(service_id: ServiceId, n: usize, property: &str) -> Vec<LogEvent> {
    let cx = IngestContext { service_id, server_id: None, node_ts: None, now: Timestamp(0) };

    parse_batch(&format!("{{\"@m\":\"x\",\"{property}\":1}}\n").repeat(n), cx).unwrap()
}

fn query(services: &[ServiceId]) -> LogQuery {
    LogQuery {
        services: services.to_vec(),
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
    }
}

#[tokio::test]
async fn a_busy_service_does_not_hide_the_others() {
    let (busy, quiet, silent) = (ServiceId::new(), ServiceId::new(), ServiceId::new());
    let all = [events(busy, 2_000, "Worker"), events(quiet, 3, "Customer")].concat();
    let selected = query(&[busy, quiet, silent]);

    let reader = Reader { events: all.clone(), answers: 9, ..Reader::default() };
    let found = sample(&reader, selected.clone()).await.unwrap();
    let names: Vec<String> = facets(&found).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["Worker", "Customer"]);
    assert_eq!(found.len(), 503);
    assert_eq!(*reader.asked.lock().unwrap(), [3, 2], "a page that is not full is the last");

    let reader = Reader { events: all.clone(), answers: 1, ..Reader::default() };
    assert_eq!(sample(&reader, selected.clone()).await.unwrap().len(), 500, "later reads may fail");
    let reader = Reader { events: all, ..Reader::default() };
    assert!(sample(&reader, selected).await.is_err());
}

#[tokio::test]
async fn one_service_is_read_once() {
    let one = ServiceId::new();
    let reader = Reader { events: events(one, 900, "Worker"), answers: 9, ..Reader::default() };
    assert_eq!(sample(&reader, query(&[one])).await.unwrap().len(), 500);
    assert_eq!(reader.asked.lock().unwrap().len(), 1);
}
