#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use forge_authz::{CedarAuthorizer, PolicyEngine};
use forge_core::model::*;
use forge_core::ports::{AuditRecorder, JobRepository, TenancyRepository};
use forge_core::*;
use forge_jobs::*;
use forge_store::Store;
use serde_json::json;

#[derive(Debug, Default)]
struct NullAudit(AtomicUsize, std::sync::Mutex<Vec<AuditEvent>>);

#[async_trait]
impl AuditRecorder for NullAudit {
    async fn record(&self, e: AuditEvent) -> DomainResult<AuditEntry> {
        self.0.fetch_add(1, Ordering::SeqCst);
        self.1.lock().unwrap().push(e.clone());

        Ok(AuditEntry {
            seq: 0,
            id: String::new(),
            at: Timestamp(0),
            actor: e.actor,
            action: e.action,
            resource: e.resource,
            workspace_id: e.workspace_id,
            outcome: e.outcome,
            details: e.details,
            source_ip: e.source_ip,
            prev_hash: String::new(),
            hash: String::new(),
            signature: String::new(),
        })
    }
}

/// Three steps; step 1 blocks until `release` is set, simulating a crash
/// window. Counts how often each step runs.
#[derive(Debug, Default)]
struct ThreeSteps {
    runs: [AtomicUsize; 3],
    block_step1: std::sync::atomic::AtomicBool,
    fail_times: AtomicUsize,
    /// What `retryable` answers.
    retryable_kind: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl JobHandler for ThreeSteps {
    fn kind(&self) -> &'static str {
        "test.three"
    }
    fn steps(&self) -> &'static [&'static str] {
        &["prepare", "apply", "verify"]
    }
    fn required_action(&self, _payload: &serde_json::Value) -> Action {
        Action::ServerManage
    }
    fn retryable(&self) -> bool {
        self.retryable_kind.load(Ordering::SeqCst)
    }
    async fn run_step(&self, index: usize, ctx: &mut StepContext) -> Result<(), StepError> {
        self.runs[index].fetch_add(1, Ordering::SeqCst);

        if index == 1 && self.block_step1.load(Ordering::SeqCst) {
            // Simulates the process dying mid-step: never returns.
            std::future::pending::<()>().await;
        }

        if index == 2 && self.fail_times.load(Ordering::SeqCst) > 0 {
            self.fail_times.fetch_sub(1, Ordering::SeqCst);
            return Err(StepError::Retryable("flaky".into()));
        }

        ctx.set_state(&format!("step{index}"), json!(true));

        Ok(())
    }
}

struct Fixture {
    store: Store,
    engine: Arc<PolicyEngine>,
    authz: Arc<CedarAuthorizer>,
    server: EntityRef,
    org: WorkspaceId,
    _dir: tempfile::TempDir,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("j.db")).await.unwrap();
    let org = Workspace { id: WorkspaceId::new(), name: "o".into(), slug: "o".into(), created_at: Timestamp(0) };
    store.create_workspace(&org).await.unwrap();
    let srv = Server {
        role: forge_core::model::NodeRole::Worker,
        display_name: None,
        id: ServerId::new(),
        workspace_id: org.id,
        environment_id: None,
        cluster_id: None,
        hostname: "h".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(0),
    };
    forge_core::ports::ServerRepository::create_server(&store, &srv).await.unwrap();
    let engine = Arc::new(PolicyEngine::new().unwrap());
    let authz = Arc::new(CedarAuthorizer::new(engine.clone(), Arc::new(store.clone())));

    Fixture { store, engine, authz, server: EntityRef::new(EntityKind::Server, srv.id), org: org.id, _dir: dir }
}

fn operator(f: &Fixture) -> (UserId, RoleBinding) {
    let user = UserId::new();
    let b = RoleBinding {
        id: RoleBindingId::new(),
        user_id: user,
        role: Role::Operator,
        scope: EntityRef::new(EntityKind::Workspace, f.org),
        created_at: Timestamp(0),
    };
    f.engine.link_binding(&b).unwrap();

    (user, b)
}

fn job_engine(f: &Fixture, handler: Arc<ThreeSteps>, worker: &str, lease: Duration) -> Arc<JobEngine> {
    job_engine_at(f, handler, worker, lease, Arc::new(SystemClock))
}

fn job_engine_at(
    f: &Fixture,
    handler: Arc<ThreeSteps>,
    worker: &str,
    lease: Duration,
    clock: Arc<dyn Clock>,
) -> Arc<JobEngine> {
    job_engine_audited(f, handler, worker, lease, (clock, Arc::new(NullAudit::default())))
}

fn job_engine_audited(
    f: &Fixture,
    handler: Arc<ThreeSteps>,
    worker: &str,
    lease: Duration,
    (clock, audit): (Arc<dyn Clock>, Arc<NullAudit>),
) -> Arc<JobEngine> {
    let mut reg = JobRegistry::new();
    reg.register(handler);

    Arc::new(JobEngine::new(
        Arc::new(f.store.clone()),
        f.authz.clone(),
        audit,
        reg,
        clock,
        EngineConfig {
            worker_id: worker.into(),
            lease,
            poll_interval: Duration::from_millis(20),
            retry: Backoff::new(Duration::from_millis(1), Duration::from_millis(5)),
            concurrency: 2,
        },
    ))
}

fn new_job(f: &Fixture, user: UserId) -> NewJob {
    NewJob {
        kind: "test.three".into(),
        workspace_id: Some(f.org),
        resource: f.server.clone(),
        principal: Principal::User(user),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({}),
        max_attempts: 3,
    }
}

async fn wait_for_status(store: &Store, id: JobId, status: JobStatus) -> Job {
    for _ in 0..200 {
        let j = store.get_job(id).await.unwrap();
        if j.status == status {
            return j;
        }

        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    panic!("job {id} never reached {status:?}");
}

#[tokio::test]
async fn job_runs_all_steps_and_persists_state() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    let e = job_engine(&f, h.clone(), "w1", Duration::from_secs(5));
    let job = e.submit(new_job(&f, user)).await.unwrap();
    assert!(e.run_once().await.unwrap());
    let done = f.store.get_job(job.id).await.unwrap();
    assert_eq!(done.status, JobStatus::Succeeded);
    assert_eq!(done.current_step, 3);
    assert_eq!(done.state, json!({"step0": true, "step1": true, "step2": true}));
    let steps = f.store.list_steps(job.id).await.unwrap();
    assert_eq!(steps.iter().map(|s| s.status.as_str()).collect::<Vec<_>>(), ["succeeded"; 3]);
}

#[tokio::test]
async fn crashed_worker_job_resumes_from_last_incomplete_step() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    h.block_step1.store(true, Ordering::SeqCst);

    // Worker A claims and "crashes" in step 1 (we abort its task).
    let a = job_engine(&f, h.clone(), "worker-a", Duration::from_millis(300));
    let job = a.submit(new_job(&f, user)).await.unwrap();
    let a_task = tokio::spawn({
        let a = a.clone();
        async move { a.run_once().await }
    });

    // Wait (bounded) until worker A is inside step 1, then "crash" it.
    for _ in 0..200 {
        if h.runs[1].load(Ordering::SeqCst) == 1 {
            break;
        }

        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    a_task.abort();
    assert_eq!(h.runs[1].load(Ordering::SeqCst), 1, "step 1 started");
    let mid = f.store.get_job(job.id).await.unwrap();
    assert_eq!((mid.status, mid.current_step), (JobStatus::Running, 1));

    // Lease expires; worker B resumes at step 1 without redoing step 0.
    h.block_step1.store(false, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(400)).await;
    let b = job_engine(&f, h.clone(), "worker-b", Duration::from_secs(5));
    assert!(b.run_once().await.unwrap());

    let done = wait_for_status(&f.store, job.id, JobStatus::Succeeded).await;
    assert_eq!(done.lease_owner, None);
    assert_eq!(h.runs[0].load(Ordering::SeqCst), 1, "step 0 not repeated");
    assert_eq!(h.runs[1].load(Ordering::SeqCst), 2, "interrupted step re-run");
    assert_eq!(h.runs[2].load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retryable_failures_back_off_then_succeed() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    h.fail_times.store(2, Ordering::SeqCst);
    let e = job_engine(&f, h.clone(), "w", Duration::from_secs(5));
    let job = e.submit(new_job(&f, user)).await.unwrap();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let runner = tokio::spawn(e.clone().run(rx));
    let done = wait_for_status(&f.store, job.id, JobStatus::Succeeded).await;
    tx.send(true).unwrap();
    runner.await.unwrap();
    assert_eq!(done.attempts, 2);
    assert_eq!(h.runs[0].load(Ordering::SeqCst), 1);
    assert_eq!(h.runs[2].load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn retries_exhausted_fails_job() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    h.fail_times.store(10, Ordering::SeqCst);
    let e = job_engine(&f, h, "w", Duration::from_secs(5));
    let job = e.submit(new_job(&f, user)).await.unwrap();
    let (tx, rx) = tokio::sync::watch::channel(false);
    let runner = tokio::spawn(e.clone().run(rx));
    let done = wait_for_status(&f.store, job.id, JobStatus::Failed).await;
    tx.send(true).unwrap();
    runner.await.unwrap();
    assert!(done.last_error.unwrap().contains("flaky"));
}

#[tokio::test]
async fn unauthorized_submission_is_denied() {
    let f = fixture().await;
    let stranger = UserId::new();
    let e = job_engine(&f, Arc::new(ThreeSteps::default()), "w", Duration::from_secs(5));
    let err = e.submit(new_job(&f, stranger)).await.unwrap_err();
    assert!(matches!(err, DomainError::Denied(_)));
}

#[tokio::test]
async fn runner_denies_when_role_revoked_after_submission() {
    let f = fixture().await;
    let (user, binding) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    let audit = Arc::new(NullAudit::default());
    let e = job_engine_audited(&f, h.clone(), "w", Duration::from_secs(5), (Arc::new(SystemClock), audit.clone()));
    let job = e.submit(new_job(&f, user)).await.unwrap();

    f.engine.unlink_binding(&binding.id.to_string()).unwrap();
    assert!(e.run_once().await.unwrap());

    let done = f.store.get_job(job.id).await.unwrap();
    assert_eq!(done.status, JobStatus::Failed);
    assert!(done.last_error.unwrap().contains("denied"));
    assert_eq!(h.runs.iter().map(|r| r.load(Ordering::SeqCst)).sum::<usize>(), 0, "no step ran");

    // The audit entry names the step that was refused.
    let events = audit.1.lock().unwrap();
    let denied = events.iter().find(|e| e.action == "job.step").unwrap();
    assert_eq!(denied.outcome, forge_core::model::AuditOutcome::Denied);
    assert_eq!(denied.details["kind"], "test.three");
    assert!(denied.details["step"].as_str().is_some_and(|s| !s.is_empty()), "{:?}", denied.details);
}

#[tokio::test]
async fn idempotent_submission_returns_same_job() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let e = job_engine(&f, Arc::new(ThreeSteps::default()), "w", Duration::from_secs(5));
    let mut nj = new_job(&f, user);
    nj.idempotency_key = Some("deploy-42".into());
    let a = e.submit(nj.clone()).await.unwrap();
    let b = e.submit(nj).await.unwrap();
    assert_eq!(a.id, b.id);
}

#[tokio::test]
async fn cancel_stops_a_running_step_at_once() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    h.block_step1.store(true, Ordering::SeqCst);

    // A long lease: without the cancel signal the step would only stop at
    // the next renewal, 20 seconds away.
    let e = job_engine(&f, h.clone(), "w", Duration::from_secs(60));
    let job = e.submit(new_job(&f, user)).await.unwrap();

    let runner = {
        let e = e.clone();
        tokio::spawn(async move { e.run_once().await })
    };

    for _ in 0..200 {
        if h.runs[1].load(Ordering::SeqCst) == 1 {
            break;
        }

        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    assert_eq!(h.runs[1].load(Ordering::SeqCst), 1, "step 1 is running");
    assert!(e.cancel(job.id, Principal::User(user), AuthzContext::default()).await.unwrap());
    let done = tokio::time::timeout(Duration::from_secs(2), runner).await;
    assert!(done.is_ok(), "the running step stopped right after the cancel");
    assert_eq!(h.runs[2].load(Ordering::SeqCst), 0, "no later step ran");
    assert_eq!(f.store.get_job(job.id).await.unwrap().status, JobStatus::Cancelled);
}

#[tokio::test]
async fn cancel_stops_job_and_requires_permission() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    let e = job_engine(&f, h, "w", Duration::from_secs(5));
    let job = e.submit(new_job(&f, user)).await.unwrap();
    let stranger = Principal::User(UserId::new());
    assert!(e.cancel(job.id, stranger, AuthzContext::default()).await.is_err());
    assert!(e.cancel(job.id, Principal::User(user), AuthzContext::default()).await.unwrap());
    assert!(!e.run_once().await.unwrap(), "cancelled job is not claimable");
}

#[tokio::test]
async fn retry_resubmits_a_failed_or_cancelled_job_only_and_requires_permission() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    h.retryable_kind.store(true, Ordering::SeqCst);
    let e = job_engine(&f, h, "w", Duration::from_secs(5));
    let mut input = new_job(&f, user);
    input.payload = json!({ "n": 7 });
    input.max_attempts = 2;
    let job = e.submit(input).await.unwrap();
    let me = Principal::User(user);

    // Still queued: nothing to retry.
    let err = e.retry(job.id, me.clone(), AuthzContext::default()).await.unwrap_err();
    assert!(matches!(err, DomainError::Conflict(_)), "{err:?}");

    // Cancelled: a stranger may not retry it; its owner's role may.
    assert!(e.cancel(job.id, me.clone(), AuthzContext::default()).await.unwrap());
    let stranger = Principal::User(UserId::new());
    let err = e.retry(job.id, stranger, AuthzContext::default()).await.unwrap_err();
    assert!(matches!(err, DomainError::Denied(_)), "{err:?}");

    let again = e.retry(job.id, me.clone(), AuthzContext::default()).await.unwrap();
    assert_ne!(again.id, job.id);
    assert_eq!((again.kind.as_str(), again.status), ("test.three", JobStatus::Queued));
    assert_eq!((&again.resource, &again.payload, again.max_attempts), (&f.server, &json!({ "n": 7 }), 2));
    assert_eq!(f.store.get_job(job.id).await.unwrap().status, JobStatus::Cancelled, "the old job is left as it was");

    // The new job runs; once it succeeded it cannot be retried.
    assert!(e.run_once().await.unwrap());
    assert_eq!(f.store.get_job(again.id).await.unwrap().status, JobStatus::Succeeded);
    let err = e.retry(again.id, me, AuthzContext::default()).await.unwrap_err();
    assert!(matches!(err, DomainError::Conflict(_)), "{err:?}");
}

fn admin(f: &Fixture) -> UserId {
    let user = UserId::new();
    let b = RoleBinding {
        id: RoleBindingId::new(),
        user_id: user,
        role: Role::WorkspaceAdmin,
        scope: EntityRef::new(EntityKind::Workspace, f.org),
        created_at: Timestamp(0),
    };
    f.engine.link_binding(&b).unwrap();

    user
}

#[tokio::test]
async fn retry_refuses_kinds_that_are_not_retryable_and_old_jobs() {
    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    let clock = Arc::new(ManualClock::new(Timestamp(1_000_000)));
    let e = job_engine_at(&f, h.clone(), "w", Duration::from_secs(5), clock.clone());
    let me = Principal::User(user);
    let job = e.submit(new_job(&f, user)).await.unwrap();
    assert!(e.cancel(job.id, me.clone(), AuthzContext::default()).await.unwrap());

    // The kind does not opt in.
    let err = e.retry(job.id, me.clone(), AuthzContext::default()).await.unwrap_err();
    assert!(matches!(&err, DomainError::Conflict(m) if m.contains("cannot be retried")), "{err:?}");

    // It opts in, but the job finished more than seven days ago.
    h.retryable_kind.store(true, Ordering::SeqCst);
    clock.advance(RETRY_WINDOW + Duration::from_secs(1));
    let err = e.retry(job.id, me.clone(), AuthzContext::default()).await.unwrap_err();
    assert!(matches!(&err, DomainError::Conflict(m) if m.contains("7 days")), "{err:?}");
}

#[tokio::test]
async fn retrying_someone_elses_job_needs_workspace_manage() {
    let f = fixture().await;
    let (alice, _) = operator(&f);
    let (bob, _) = operator(&f);
    let boss = admin(&f);
    let h = Arc::new(ThreeSteps::default());
    h.retryable_kind.store(true, Ordering::SeqCst);
    let e = job_engine(&f, h, "w", Duration::from_secs(5));
    let job = e.submit(new_job(&f, alice)).await.unwrap();
    assert!(e.cancel(job.id, Principal::User(alice), AuthzContext::default()).await.unwrap());

    // Another operator holds job.retry but not workspace.manage.
    let err = e.retry(job.id, Principal::User(bob), AuthzContext::default()).await.unwrap_err();
    assert!(matches!(&err, DomainError::Denied(m) if m.contains("workspace.manage")), "{err:?}");

    // A workspace administrator may; the new job is theirs.
    let again = e.retry(job.id, Principal::User(boss), AuthzContext { mfa: true }).await.unwrap();
    assert_eq!(again.principal, Principal::User(boss));
}

/// D-284: a disabled principal's queued job is refused at its next step,
/// and disabling cancels the principal's open jobs.
#[tokio::test]
async fn a_disabled_principals_jobs_are_refused_and_cancelled() {
    use forge_core::permissions::PrincipalLiveness;

    let f = fixture().await;
    let (user, _) = operator(&f);
    let h = Arc::new(ThreeSteps::default());
    let e = job_engine(&f, h.clone(), "w", Duration::from_secs(5));
    let first = e.submit(new_job(&f, user)).await.unwrap();

    f.engine.deactivate(user);
    assert!(e.run_once().await.unwrap());
    let done = f.store.get_job(first.id).await.unwrap();
    assert_eq!(done.status, JobStatus::Failed);
    assert!(done.last_error.as_deref().is_some_and(|m| m.contains("disabled")), "{:?}", done.last_error);
    assert_eq!(h.runs.iter().map(|r| r.load(Ordering::SeqCst)).sum::<usize>(), 0, "no step ran");

    // Queued while still enabled, then the account is disabled: cancelled.
    f.engine.reactivate(user);
    let queued = e.submit(new_job(&f, user)).await.unwrap();
    let other = operator(&f).0;
    let theirs = e.submit(new_job(&f, other)).await.unwrap();
    f.engine.deactivate(user);
    let cancelled = e.cancel_jobs_of(&Principal::User(user), "user:admin").await.unwrap();
    assert_eq!(cancelled, [queued.id]);
    assert_eq!(f.store.get_job(queued.id).await.unwrap().status, JobStatus::Cancelled);
    assert_eq!(f.store.get_job(theirs.id).await.unwrap().status, JobStatus::Queued, "other people's jobs stay");
    assert!(e.cancel_jobs_of(&Principal::User(user), "user:admin").await.unwrap().is_empty(), "safe to repeat");
}
