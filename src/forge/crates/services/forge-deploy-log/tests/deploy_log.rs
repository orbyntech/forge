//! Deploy runs in the deployments feed and its counts: a manual deploy, a
//! webhook deploy and a stack deploy each show with their source, and their
//! state follows their jobs. Real SQLite in a temp dir.

#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

use std::sync::Arc;

use forge_core::deploy::DeploymentState;
use forge_core::deploy_feed::{DeploySource, DeployTarget, DeploymentFeed, FeedEntry, FeedFilter, fill};
use forge_core::model::{JobStatus, NewJob};
use forge_core::ports::JobRepository;
use forge_core::time_buckets::{BucketWidth, TimeWindow};
use forge_core::*;
use forge_deploy_log::{DeployLog, DeployRequest};
use forge_store::Store;

const HOUR: i64 = 3_600_000;

struct Fixture {
    store: Store,
    log: DeployLog,
    clock: Arc<ManualClock>,
    ws: WorkspaceId,
    user: Principal,
    _dir: tempfile::TempDir,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(HOUR)));
    let log = DeployLog::new(Arc::new(store.clone()), clock.clone());

    Fixture { store, log, clock, ws: WorkspaceId::new(), user: Principal::User(UserId::new()), _dir: dir }
}

impl Fixture {
    async fn job(&self) -> JobId {
        let job = NewJob {
            kind: "app".into(),
            workspace_id: Some(self.ws),
            resource: EntityRef::workspace(self.ws),
            principal: self.user.clone(),
            context: AuthzContext::default(),
            idempotency_key: None,
            payload: serde_json::json!({}),
            max_attempts: 1,
        };

        let id = self.store.insert_job(job, self.clock.now()).await.unwrap().0.id;

        // Jobs are claimed oldest first: one millisecond apart keeps the order.
        self.clock.advance(std::time::Duration::from_millis(1));

        id
    }

    /// Claims the next queued job and ends it with `status` at `at`.
    async fn finish_next(&self, status: JobStatus, at: i64) -> JobId {
        let job = self.store.claim_job("w", Timestamp(at), Timestamp(at + HOUR)).await.unwrap().unwrap();
        self.store.finish_job(job.id, job.lease_token, status, None, Timestamp(at)).await.unwrap();

        job.id
    }

    async fn record(&self, target: DeployTarget, source: DeploySource, jobs: Vec<JobId>) -> DeploymentId {
        let req = DeployRequest { workspace: self.ws, target, source, jobs, by: self.user.clone() };

        self.log.record(req).await.unwrap().unwrap()
    }

    fn all(&self) -> FeedFilter {
        FeedFilter {
            workspace: self.ws,
            project: None,
            environment: None,
            service: None,
            since: None,
            before: None,
            limit: 50,
        }
    }

    async fn feed(&self) -> Vec<FeedEntry> {
        self.store.feed(&self.all()).await.unwrap()
    }
}

#[tokio::test]
async fn manual_webhook_and_stack_deploys_show_with_their_source_and_jobs() {
    let fx = fixture().await;
    let (svc, stack) = (ServiceId::new(), StackId::new());

    let a = fx.job().await;
    let b = fx.job().await;
    let manual = fx.record(DeployTarget::Service(svc), DeploySource::Manual, vec![a, b]).await;
    fx.clock.advance(std::time::Duration::from_millis(10));
    let c = fx.job().await;
    let hook = fx.record(DeployTarget::Service(svc), DeploySource::Webhook, vec![c]).await;
    fx.clock.advance(std::time::Duration::from_millis(10));
    let d = fx.job().await;
    let stacked = fx.record(DeployTarget::Stack(stack), DeploySource::Stack, vec![d]).await;

    let rows = fx.feed().await;
    let shape: Vec<_> = rows.iter().map(|r| (r.id, r.source, r.service_id, r.stack_id, r.jobs.clone())).collect();
    assert_eq!(
        shape,
        [
            (stacked, DeploySource::Stack, None, Some(stack), vec![d]),
            (hook, DeploySource::Webhook, Some(svc), None, vec![c]),
            (manual, DeploySource::Manual, Some(svc), None, vec![a, b]),
        ]
    );
    assert!(rows.iter().all(|r| r.state == DeploymentState::Running && r.finished_at.is_none()));
    assert!(rows.iter().all(|r| r.created_by == fx.user && r.kind.is_none() && r.release_number.is_none()));

    // Only the service filter's runs.
    let f = FeedFilter { service: Some(svc), ..fx.all() };
    assert_eq!(fx.store.feed(&f).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_runs_state_follows_its_jobs_in_the_feed_and_the_counts() {
    let fx = fixture().await;
    let svc = ServiceId::new();
    let (a, b) = (fx.job().await, fx.job().await);
    let manual = fx.record(DeployTarget::Service(svc), DeploySource::Manual, vec![a, b]).await;
    let c = fx.job().await;
    let hook = fx.record(DeployTarget::Service(svc), DeploySource::Webhook, vec![c]).await;
    let state_of = |rows: &[FeedEntry], id| rows.iter().find(|r| r.id == id).map(|r| (r.state, r.finished_at));

    // One of the manual deploy's two jobs done: still running.
    assert_eq!(fx.finish_next(JobStatus::Succeeded, HOUR + 5).await, a);
    assert_eq!(state_of(&fx.feed().await, manual), Some((DeploymentState::Running, None)));

    // Both done: succeeded, finished at the last job's end.
    fx.finish_next(JobStatus::Succeeded, HOUR + 7).await;
    fx.finish_next(JobStatus::Failed, HOUR + 9).await;
    let rows = fx.feed().await;
    assert_eq!(state_of(&rows, manual), Some((DeploymentState::Succeeded, Some(Timestamp(HOUR + 7)))));
    assert_eq!(state_of(&rows, hook), Some((DeploymentState::Failed, Some(Timestamp(HOUR + 9)))));

    // Counted in the stats: two deploys in the hour, one failed.
    let w = TimeWindow::new(Some(Timestamp(0)), Timestamp(2 * HOUR), BucketWidth::Hour);
    let buckets = fill(&w, &fx.store.feed_counts(&fx.all(), &w).await.unwrap());
    let hour = buckets.iter().find(|b| b.t == HOUR).unwrap();
    assert_eq!((hour.total, hour.failed, hour.rolled_back), (2, 1, 0));
}

#[tokio::test]
async fn a_deploy_without_jobs_or_from_a_release_is_not_a_run() {
    let fx = fixture().await;
    let target = DeployTarget::Service(ServiceId::new());
    let req = |source| DeployRequest { workspace: fx.ws, target, source, jobs: Vec::new(), by: fx.user.clone() };

    assert_eq!(fx.log.record(req(DeploySource::Manual)).await.unwrap(), None);
    assert!(matches!(fx.log.record(req(DeploySource::Release)).await, Err(DomainError::Invalid(_))));
    assert!(fx.feed().await.is_empty());
}
