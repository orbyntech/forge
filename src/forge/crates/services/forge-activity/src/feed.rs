//! The feed: describes job events and node changes once, stores them for the
//! panel's history and hands them to every open console.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use forge_core::activity::{
    Activity, ActivityCategory, ActivityRepository, ActivitySeverity as Severity, ActivitySource, NamedRef,
};
use forge_core::model::{AgentStatus, Job, JobStatus};
use forge_core::ports::JobRepository;
use forge_core::{Clock, DomainResult, EntityRef, JobId, ServerId, Timestamp};
use forge_jobs::{JobEngine, JobEvent};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, watch};

use crate::describe::{Described, describe, rollout_stage, short_error, step_label};
use crate::directory::Directory;
use crate::sources::Sources;

/// How often the sources and running rollouts are read.
const TICK: Duration = Duration::from_secs(2);
/// How often old events are deleted.
const SWEEP: Duration = Duration::from_secs(3600);
const DAY_MS: i64 = 86_400_000;
/// How many days history is kept.
pub const KEEP_DAYS: u32 = 14;
const KEEP_MS: i64 = KEEP_DAYS as i64 * DAY_MS;
/// How long background checks are kept.
const KEEP_BACKGROUND_MS: i64 = DAY_MS;
/// Unfinished jobs looked at after a restart.
const RECOVER: u32 = 500;

/// A node that came, went or was taken out.
#[derive(Debug, Clone, Copy)]
pub struct NodeChange {
    pub server_id: ServerId,
    pub status: AgentStatus,
}

impl NodeChange {
    #[must_use]
    pub const fn new(server_id: ServerId, status: AgentStatus) -> Self {
        Self { server_id, status }
    }
}

/// Everything the feed is built from.
#[derive(Debug)]
pub struct ActivityFeed {
    store: Arc<dyn ActivityRepository>,
    jobs: Arc<JobEngine>,
    job_store: Arc<dyn JobRepository>,
    sources: Sources,
    pub(crate) directory: Directory,
    clock: Arc<dyn Clock>,
    nodes: broadcast::Sender<NodeChange>,
    events: broadcast::Sender<Arc<Activity>>,
}

/// The jobs that have not ended, as described when they were first seen.
type Tracked = HashMap<JobId, Described>;

impl ActivityFeed {
    #[must_use]
    pub fn new(
        store: Arc<dyn ActivityRepository>,
        jobs: (Arc<JobEngine>, Arc<dyn JobRepository>),
        sources: Sources,
        directory: Directory,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let (nodes, _) = broadcast::channel(1024);
        let (events, _) = broadcast::channel(1024);

        Self { store, jobs: jobs.0, job_store: jobs.1, sources, directory, clock, nodes, events }
    }

    /// Events as they happen. The reader checks `visible_to` before it
    /// passes one on.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Activity>> {
        self.events.subscribe()
    }

    /// Reports a node change.
    pub fn node_changed(&self, change: NodeChange) {
        // Nobody listens before `run` starts and after it stopped.
        let _ = self.nodes.send(change);
    }

    /// The stored events before `before`, newest first; the reader checks
    /// `visible_to`.
    pub async fn recent(&self, before: Option<Timestamp>, background: bool, limit: u32) -> DomainResult<Vec<Activity>> {
        self.store.recent_activity(before, background, limit).await
    }

    /// Runs until `shutdown`.
    pub async fn run(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let mut jobs = self.jobs.subscribe();
        let mut nodes = self.nodes.subscribe();
        let mut tracked = Tracked::new();
        let mut cursors = self.sources.start(&self.clock).await;
        let mut tick = tokio::time::interval(TICK);
        let mut sweep = tokio::time::interval(SWEEP);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.recover(&mut tracked).await;

        loop {
            tokio::select! {
                _ = shutdown.changed() => break,
                e = jobs.recv() => match e {
                    Ok(e) => self.on_job(&mut tracked, &e).await,
                    Err(RecvError::Lagged(n)) => {
                        tracing::warn!(missed = n, "live events fell behind the job engine; reading the jobs again");
                        self.recover(&mut tracked).await;
                    }
                    Err(RecvError::Closed) => break,
                },
                n = nodes.recv() => {
                    if let Ok(n) = n {
                        self.on_node(n).await;
                    }
                }
                _ = tick.tick() => {
                    self.follow_rollouts(&mut tracked).await;

                    for a in self.sources.read(&mut cursors, &self.directory, &self.clock).await {
                        self.add(a).await;
                    }

                    self.sources.save(&mut cursors).await;
                }
                _ = sweep.tick() => self.sweep().await,
            }
        }
    }

    /// Stores and sends an event that replaces the one with its id.
    pub(crate) async fn put(&self, a: Activity) {
        // The console must hear about it even when the history cannot be written.
        if let Err(e) = self.store.put_activity(&a).await {
            tracing::warn!(error = %e, "storing a live event failed");
        }

        self.send(a);
    }

    /// Stores and sends an event unless it is stored already.
    async fn add(&self, a: Activity) {
        match self.store.add_activity(&a).await {
            Ok(false) => {}
            Ok(true) => self.send(a),
            Err(e) => {
                tracing::warn!(error = %e, "storing a live event failed");
                self.send(a);
            }
        }
    }

    pub(crate) async fn stored(&self, id: &str) -> DomainResult<Option<Activity>> {
        self.store.get_activity(id).await
    }

    fn send(&self, a: Activity) {
        // No open console is fine.
        let _ = self.events.send(Arc::new(a));
    }

    async fn on_job(&self, tracked: &mut Tracked, e: &JobEvent) {
        let mut d = match tracked.remove(&e.job.id) {
            Some(d) => d,
            None => self.described(&e.job).await,
        };

        progress(&mut d.activity, &e.job, e.step, e.at);
        let ended = e.job.status.is_terminal();

        // A check that nobody asked for is stored only once it ended.
        if ended || !d.activity.background {
            self.put(d.activity.clone()).await;
        } else {
            self.send(d.activity.clone());
        }

        if !ended {
            tracked.insert(e.job.id, d);
        }
    }

    async fn described(&self, job: &Job) -> Described {
        let mut d = describe(job, self.jobs.required_action(job), &self.directory).await;

        // A job seen for the first time may have started before this process.
        if job.status != JobStatus::Queued || job.current_step > 0 {
            match self.job_store.list_steps(job.id).await {
                Ok(steps) => {
                    if let ActivitySource::Job(j) = &mut d.activity.source {
                        j.started_at = steps.iter().map(|s| s.started_at).min();
                    }
                }
                Err(e) => tracing::warn!(error = %e, "reading a job's steps for its live event failed"),
            }
        }

        d
    }

    /// Reads the jobs again whose event says that they have not ended:
    /// events were missed while the server was down or busy.
    async fn recover(&self, tracked: &mut Tracked) {
        let ids = match self.store.unfinished_activity(RECOVER).await {
            Ok(ids) => ids,
            Err(e) => return tracing::warn!(error = %e, "reading unfinished live events failed"),
        };

        for id in ids {
            let job = match self.job_store.get_job(id).await {
                Ok(j) => j,
                Err(e) => {
                    tracing::debug!(error = %e, job = %id, "the job of a live event is gone");
                    continue;
                }
            };

            let mut d = self.described(&job).await;
            progress(&mut d.activity, &job, None, job.updated_at);

            if job.status.is_terminal() {
                tracked.remove(&id);
                self.put(d.activity).await;
            } else {
                tracked.entry(id).or_insert(d);
            }
        }
    }

    /// A rollout's stage changes inside one job step.
    async fn follow_rollouts(&self, tracked: &mut Tracked) {
        for d in tracked.values_mut() {
            let Some(id) = d.deployment else { continue };
            let ActivitySource::Job(j) = &mut d.activity.source else { continue };

            if j.status != JobStatus::Running {
                continue;
            }

            let Some(stage) = self.directory.deployment(id).await.as_ref().and_then(rollout_stage) else { continue };

            if j.step_label.as_deref() != Some(stage) {
                j.step_label = Some(stage.to_owned());
                d.activity.at = self.clock.now();
                self.put(d.activity.clone()).await;
            }
        }
    }

    async fn on_node(&self, n: NodeChange) {
        let node = self.directory.node(n.server_id).await;
        let name = node.as_ref().map_or("A node", |n| n.name.as_str());

        let (what, severity) = match n.status {
            AgentStatus::Online => ("is online", Severity::Ok),
            AgentStatus::Offline => ("is offline", Severity::Failure),
            AgentStatus::Pending => ("enrolled", Severity::Info),
            AgentStatus::Revoked => ("was taken out of Forge", Severity::Warning),
        };

        let at = self.clock.now();

        let a = Activity {
            severity,
            node: node.clone(),
            source: ActivitySource::Server { server_id: n.server_id, status: n.status },
            visible_to: vec![EntityRef::server(n.server_id)],
            ..plain(format!("node:{}:{}", n.server_id, at.0), at, ActivityCategory::Node, format!("{name} {what}"))
        };
        self.add(a).await;
    }

    async fn sweep(&self) {
        let now = self.clock.now().0;

        match self.store.sweep_activity(Timestamp(now - KEEP_MS), Timestamp(now - KEEP_BACKGROUND_MS)).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(removed = n, "old live events removed"),
            Err(e) => tracing::warn!(error = %e, "live event retention failed"),
        }
    }
}

/// Applies a job event to the job's line.
fn progress(a: &mut Activity, job: &Job, step: Option<&str>, at: Timestamp) {
    let ActivitySource::Job(j) = &mut a.source else { return };
    a.at = at;
    j.status = job.status;

    if let Some(s) = step
        && j.step.as_deref() != Some(s)
    {
        j.step = Some(s.to_owned());
        j.step_label = Some(step_label(s));
    }

    if job.status == JobStatus::Running && j.started_at.is_none() {
        j.started_at = Some(at);
    }

    if job.status.is_terminal() {
        j.finished_at = Some(at);
    }

    a.severity = match job.status {
        JobStatus::Succeeded => Severity::Ok,
        JobStatus::Failed => Severity::Failure,
        _ => Severity::Info,
    };

    if job.status == JobStatus::Failed {
        let (step, error) = short_error(job.last_error.as_deref().unwrap_or(""));

        // A rollout keeps the stage it failed in, which says more than its step.
        if let Some(s) = step
            && j.step.as_deref() != Some(s)
        {
            j.step = Some(s.to_owned());
            j.step_label = Some(step_label(s));
        }

        j.error = Some(error);

        // A failure is never routine.
        a.background = false;
    }
}

/// An event with nothing but its words.
pub(crate) fn plain(id: String, at: Timestamp, category: ActivityCategory, title: String) -> Activity {
    Activity {
        id,
        at,
        category,
        severity: Severity::Info,
        title,
        detail: None,
        background: false,
        service: None,
        stack: None,
        node: None::<NamedRef>,
        environment: None,
        actor: None,
        source: ActivitySource::Activity { count: None },
        visible_to: Vec::new(),
    }
}
