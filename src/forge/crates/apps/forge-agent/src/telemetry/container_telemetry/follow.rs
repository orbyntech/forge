//! Following the running containers' output and the `/events` stream.

use std::collections::HashMap;
use std::time::Instant;

use http_body_util::BodyExt;
use tokio::task::JoinSet;

use super::collector::{Collector, MAX_RETRY, QUICK, RETRY, STATS_EVERY};
use super::docker_api::{Event, Inspect, Listed};
use super::{Demux, Line, split_timestamp};
use crate::error::{AgentError, AgentResult};

/// Longest `/events` record held while waiting for its newline.
const MAX_EVENT: usize = 64 * 1024;

impl Collector {
    /// Follows every running container and samples them, until aborted.
    /// Only the logs of the services in `apps` are followed.
    pub(super) async fn collect(self, exclude: Vec<String>, apps: super::LogApps) {
        let mut stats = tokio::time::interval(STATS_EVERY);
        stats.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut wait = RETRY;
        let mut last_error = String::new();

        // Native services' journals ride along; dropped (and stopped)
        // with this future when the collection stops.
        let mut side = JoinSet::new();
        let (push_to, resume_from) = (self.clone(), self.clone());
        let (file_push, dir) = (self.clone(), self.dir.clone());
        let (file_apps, journal_apps) = (apps.clone(), apps.clone());
        side.spawn(async move {
            crate::telemetry::file_tail::run(dir, file_apps, move |l| {
                file_push.with(|s| s.buffer.push(l));
            })
            .await;
        });
        side.spawn(async move {
            crate::telemetry::journal_follow::run(
                journal_apps,
                move |l| {
                    push_to.with(|s| s.buffer.push(l));
                },
                move |id| resume_from.with(|s| s.buffer.resume_after(id)),
            )
            .await;
        });

        loop {
            let mut followers: HashMap<String, tokio::task::AbortHandle> = HashMap::new();
            let mut tasks = JoinSet::new();
            let started = Instant::now();

            let sel = Selection { exclude: &exclude, apps: &apps };

            if let Err(e) = self.watch(sel, &mut followers, &mut tasks, &mut stats).await {
                let e = e.to_string();

                // Said once, not every retry (a node without Docker).
                if e != last_error {
                    eprintln!("forge-agent-helper: container telemetry: {e}");
                    last_error = e;
                }
            }

            // Dropping the set stops every follower; positions are kept.
            drop(tasks);
            wait = if started.elapsed() > MAX_RETRY { RETRY } else { (wait * 2).min(MAX_RETRY) };
            tokio::time::sleep(wait).await;
        }
    }

    async fn watch(
        &self,
        sel: Selection<'_>,
        followers: &mut HashMap<String, tokio::task::AbortHandle>,
        tasks: &mut JoinSet<()>,
        stats: &mut tokio::time::Interval,
    ) -> AgentResult<()> {
        let filters = r#"{"type":["container"],"event":["start","destroy"]}"#;
        let path =
            format!("/events?filters={}", url::form_urlencoded::byte_serialize(filters.as_bytes()).collect::<String>());
        let mut events = crate::docker::stream_at(&self.socket, &path, QUICK)
            .await?
            .ok_or_else(|| AgentError::failed("Docker has no events endpoint"))?;

        // Containers already running when the watch starts.
        let (status, body) = crate::docker::call_at(&self.socket, "GET", "/containers/json", None, QUICK).await?;
        if status != 200 {
            return Err(crate::docker::docker_error(status, &body));
        }

        let running: Vec<Listed> = serde_json::from_slice(&body).map_err(AgentError::from)?;

        for c in running {
            self.follow(c.id, sel, followers, tasks);
        }

        let mut partial: Vec<u8> = Vec::new();

        loop {
            tokio::select! {
                frame = events.frame() => {
                    let Some(frame) = frame else { return Err(AgentError::failed("Docker closed the event stream")) };
                    let frame = frame.map_err(AgentError::from)?;
                    let Ok(data) = frame.into_data() else { continue };
                    partial.extend_from_slice(&data);
                    while let Some(nl) = partial.iter().position(|b| *b == b'\n') {
                        let rec: Vec<u8> = partial.drain(..=nl).collect();
                        match serde_json::from_slice::<Event>(&rec) {
                            Ok(ev) if ev.action == "start" => self.follow(ev.actor.id, sel, followers, tasks),
                            Ok(ev) if ev.action == "destroy" => self.forget(&ev.actor.id).await,
                            Ok(_) => {}
                            Err(e) => eprintln!("forge-agent-helper: unreadable Docker event: {e}"),
                        }
                    }
                    if partial.len() > MAX_EVENT {
                        partial.clear();
                    }
                }
                _ = stats.tick() => self.sample(sel.exclude).await,
                Some(_) = tasks.join_next() => {}
            }
            followers.retain(|_, h| !h.is_finished());
        }
    }

    fn follow(
        &self,
        id: String,
        sel: Selection<'_>,
        followers: &mut HashMap<String, tokio::task::AbortHandle>,
        tasks: &mut JoinSet<()>,
    ) {
        if !crate::helper::valid_container_id(&id) || followers.get(&id).is_some_and(|h| !h.is_finished()) {
            return;
        }

        let me = self.clone();
        let exclude = sel.exclude.to_vec();
        let apps = sel.apps.clone();
        let key = id.clone();
        let h = tasks.spawn(async move {
            if let Err(e) = me.follow_one(&id, Selection { exclude: &exclude, apps: &apps }).await {
                eprintln!("forge-agent-helper: following container {}: {e}", super::short_id(&id));
            }
        });
        followers.insert(key, h);
    }

    pub(super) async fn inspect(&self, id: &str) -> AgentResult<Option<Inspect>> {
        let (status, body) =
            crate::docker::call_at(&self.socket, "GET", &format!("/containers/{id}/json"), None, QUICK).await?;

        match status {
            200 => serde_json::from_slice(&body).map(Some).map_err(AgentError::from),
            404 => Ok(None),
            _ => Err(crate::docker::docker_error(status, &body)),
        }
    }

    async fn follow_one(&self, id: &str, sel: Selection<'_>) -> AgentResult<()> {
        let Some(c) = self.inspect(id).await? else { return Ok(()) };
        if c.excluded(sel.exclude) {
            return Ok(());
        }

        let mut meta = c.meta();

        // An adopted container has no `forge.app` label until its first
        // deploy: its lines get the service's.
        if meta.labels.forge_app.is_empty()
            && let Some(app) = super::adopted_app(&meta.name, sel.apps)
        {
            app.clone_into(&mut meta.labels.forge_app);
        }

        // Only the services marked for log collection.
        if !super::logs_wanted(&meta.labels.forge_app, sel.apps) {
            return Ok(());
        }

        let after = self.with(|s| s.buffer.resume_after(&meta.id));

        // `since` is whole seconds at most this precise; lines up to the
        // resume point are skipped by the buffer.
        let since = after
            .map(|ns| format!("&since={}.{:09}", ns.div_euclid(1_000_000_000), ns.rem_euclid(1_000_000_000)))
            .unwrap_or_default();
        let path = format!("/containers/{id}/logs?follow=1&stdout=1&stderr=1&timestamps=1{since}");
        let Some(mut body) = crate::docker::stream_at(&self.socket, &path, QUICK).await? else { return Ok(()) };
        let mut demux = Demux::new(c.config.tty);

        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(AgentError::from)?;
            let Ok(data) = frame.into_data() else { continue };
            let lines: Vec<Line> = demux
                .push(&data)
                .into_iter()
                .filter_map(|(stream, raw)| {
                    let (ts_ns, line) = split_timestamp(&raw)?;
                    Some(Line { container: meta.clone(), stream, ts_ns, line })
                })
                .collect();

            if !lines.is_empty() {
                self.with(|s| {
                    for l in lines {
                        s.buffer.push(l);
                    }
                });
            }
        }

        Ok(())
    }

    async fn forget(&self, id: &str) {
        if self.with(|s| {
            s.counters.remove(&super::short_id(id));
            s.buffer.forget(&super::short_id(id))
        }) {
            self.save().await;
        }
    }
}

/// What the collection follows: the exclude list and the services
/// whose logs are collected.
#[derive(Clone, Copy)]
struct Selection<'a> {
    exclude: &'a [String],
    apps: &'a super::LogApps,
}
