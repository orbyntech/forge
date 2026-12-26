//! The node's own list of recent Docker events. Docker keeps only its last
//! 256, and every command health check adds three, so on a busy node the
//! starts and stops are gone within minutes (D-321).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use http_body_util::BodyExt;
use serde_json::Value;

use super::exits::Exits;
use super::{MAX_EVENTS, QUICK, event_view, is_exec};
use crate::docker::{stream_at, unreported};
use crate::error::AgentResult;

/// Longest event held while waiting for its newline.
const MAX_LINE: usize = 64 * 1024;
/// Pause before following again (Docker restarted, or is not installed).
const RETRY: Duration = Duration::from_secs(15);
/// How far back Docker is asked for events at the start, in seconds.
const FIRST_SINCE: u64 = 86_400;

#[derive(Debug, Default)]
struct Kept {
    /// Oldest first: Docker's time in nanoseconds and the event as reported.
    events: VecDeque<(i64, Value)>,
    /// Containers that ended by themselves.
    exits: Exits,
    /// Whether Docker's events are being followed now.
    live: bool,
}

/// The newest [`MAX_EVENTS`] events of this helper run. Cheap to share.
#[derive(Debug, Clone, Default)]
pub struct EventLog(Arc<Mutex<Kept>>);

impl EventLog {
    fn with<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Follows the events of the Docker engine at `socket`, for as long as
    /// the helper runs.
    pub async fn record(self, socket: &Path) {
        loop {
            // Why it ended does not matter: reading the events asks Docker
            // directly meanwhile and reports its error.
            let _ = self.follow(socket).await;
            self.with(|k| k.live = false);
            tokio::time::sleep(RETRY).await;
        }
    }

    pub(super) async fn follow(&self, socket: &Path) -> AgentResult<()> {
        let now = super::unix_secs()?;
        let last = self.with(|k| k.events.back().map(|(ns, _)| ns / 1_000_000_000));
        let since = last.map_or_else(|| now.saturating_sub(FIRST_SINCE).to_string(), |s| s.to_string());

        let mut body = stream_at(socket, &format!("/events?since={since}"), QUICK)
            .await?
            .ok_or_else(|| unreported("container events"))?;
        self.with(|k| k.live = true);
        let mut partial: Vec<u8> = Vec::new();

        while let Some(frame) = body.frame().await {
            let Ok(data) = frame?.into_data() else { continue };
            partial.extend_from_slice(&data);

            while let Some(end) = partial.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = partial.drain(..=end).collect();

                if let Ok(event) = serde_json::from_slice::<Value>(&line) {
                    self.push(&event);
                }
            }

            if partial.len() > MAX_LINE {
                partial.clear();
            }
        }

        Ok(())
    }

    /// Adds one event as Docker sent it. After a reconnect Docker repeats
    /// those of the last second: they are skipped.
    pub(super) fn push(&self, event: &Value) {
        let Some(ns) = event["timeNano"].as_i64() else { return };

        if is_exec(event) {
            return;
        }

        let view = event_view(event);

        self.with(|k| {
            if k.events.iter().rev().take_while(|(t, _)| *t >= ns).any(|(t, v)| *t == ns && *v == view) {
                return;
            }

            if k.events.len() == MAX_EVENTS {
                k.events.pop_front();
            }

            k.events.push_back((ns, view));
            k.exits.push(event);
        });
    }

    /// Containers that ended by themselves after `after_ms`, oldest first.
    #[must_use]
    pub fn exits_after(&self, after_ms: i64) -> Vec<forge_proto::messages::ContainerExit> {
        self.with(|k| k.exits.after(after_ms))
    }

    /// The events since `since` (Unix seconds), newest first. `None` while
    /// Docker is not followed.
    pub(super) fn since(&self, since: u64) -> Option<Vec<Value>> {
        let from = i64::try_from(since).unwrap_or(i64::MAX).saturating_mul(1_000_000_000);

        self.with(|k| {
            k.live.then(|| k.events.iter().rev().filter(|(t, _)| *t >= from).map(|(_, v)| v.clone()).collect())
        })
    }
}
