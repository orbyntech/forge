//! Approvals and break-glass against the real store (D-336).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap is fine in test code (CLAUDE.md)"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use forge_core::model::{AgentStatus, NodeRole, Server, User, Workspace};
use forge_core::permissions::{Group, PermissionRepository, ServiceAccount};
use forge_core::ports::{ServerRepository, TenancyRepository, UserRepository};
use forge_core::remote_requests::*;
use forge_core::*;
use forge_remote_policy::{ApprovalPorts, Approvals, Directory, NewRequest, NotYours};
use forge_store::Store;

const MIN: i64 = 60_000;

/// Remembers what was raised and settled.
#[derive(Debug, Default)]
struct Alarms(Mutex<Vec<String>>);

#[async_trait]
impl RemoteAlarms for Alarms {
    async fn raise(&self, a: &RemoteAlarm) -> DomainResult<()> {
        self.0.lock().unwrap().push(format!("+ {}", a.text));

        Ok(())
    }

    async fn settle(&self, _: RemoteEvent, _: WorkspaceId, _: &str, why: &str) -> DomainResult<()> {
        self.0.lock().unwrap().push(format!("- {why}"));

        Ok(())
    }
}

struct World {
    approvals: Arc<Approvals>,
    alarms: Arc<Alarms>,
    store: Store,
    clock: Arc<ManualClock>,
    workspace: WorkspaceId,
    node: ServerId,
    ann: UserId,
    bob: UserId,
    eve: UserId,
    _dir: tempfile::TempDir,
}

fn person(id: UserId, name: &str) -> User {
    User {
        id,
        username: Some(name.into()),
        email: None,
        display_name: name.into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(0),
    }
}

fn server(id: ServerId, workspace_id: WorkspaceId) -> Server {
    Server {
        id,
        workspace_id,
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        hostname: "lab-a".into(),
        display_name: None,
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(0),
    }
}

async fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(MIN)));
    let (workspace, node) = (WorkspaceId::new(), ServerId::new());
    let ws = Workspace { id: workspace, name: "Default".into(), slug: "default".into(), created_at: Timestamp(0) };
    store.create_workspace(&ws).await.unwrap();
    store.create_server(&server(node, workspace)).await.unwrap();
    let [ann, bob, eve] = [UserId::new(), UserId::new(), UserId::new()];

    for (id, name) in [(ann, "ann"), (bob, "bob"), (eve, "eve")] {
        store.create_user(&person(id, name)).await.unwrap();
    }

    let shared = Arc::new(store.clone());
    let alarms = Arc::new(Alarms::default());
    let names = Directory {
        users: shared.clone(),
        groups: shared.clone(),
        servers: shared.clone(),
        clusters: shared.clone(),
        tenancy: shared.clone(),
    };
    let approvals = Arc::new(Approvals::new(ApprovalPorts {
        requests: shared.clone(),
        groups: shared.clone(),
        settings: shared,
        alarms: alarms.clone(),
        names: Arc::new(names),
        clock: clock.clone(),
    }));

    World { approvals, alarms, store, clock, workspace, node, ann, bob, eve, _dir: dir }
}

impl World {
    fn wanted(&self) -> Wanted {
        Wanted {
            requester: self.ann,
            kind: RequestKind::Command,
            server_id: Some(self.node),
            account: "root".into(),
            container: None,
            command_sha256: Some("c".repeat(64)),
            stdin_sha256: None,
            tty: false,
            minutes: None,
            assignment: None,
        }
    }

    fn new_request(&self, approvers: u8, group: Option<GroupId>) -> NewRequest {
        NewRequest {
            workspace: self.workspace,
            wanted: self.wanted(),
            command: Some("systemctl restart nginx".into()),
            stdin_bytes: 0,
            reason: Some("ticket 1".into()),
            needs: vec![Need { rule: "restart".into(), approvers, group }],
        }
    }

    async fn asked(&self, approvers: u8) -> RemoteRequest {
        self.approvals.ask(self.new_request(approvers, None)).await.unwrap().0
    }

    async fn approve(&self, id: RemoteRequestId, by: UserId) -> DomainResult<RemoteRequest> {
        self.approvals.decide(id, by, true, None).await
    }

    fn alarms(&self) -> Vec<String> {
        self.alarms.0.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn an_approval_is_for_exactly_one_thing() {
    let w = world().await;
    let r = w.asked(1).await;
    assert_eq!(w.approve(r.id, w.bob).await.unwrap().status, RequestStatus::Approved);
    assert_eq!(w.approvals.find(&w.wanted()).await.unwrap().unwrap().id, r.id);

    let other = w.wanted();

    for changed in [
        Wanted { requester: w.eve, ..other.clone() },
        Wanted { server_id: Some(ServerId::new()), ..other.clone() },
        Wanted { account: "app".into(), ..other.clone() },
        Wanted { command_sha256: Some(format!("{}d", "c".repeat(63))), ..other.clone() },
        Wanted { stdin_sha256: Some("e".repeat(64)), ..other.clone() },
        Wanted { tty: true, ..other.clone() },
        Wanted { kind: RequestKind::Shell, ..other.clone() },
        Wanted { minutes: Some(90), ..other.clone() },
        Wanted { container: Some("web".into()), ..other },
    ] {
        assert_eq!(w.approvals.find(&changed).await.unwrap(), None, "{changed:?}");
    }
}

#[tokio::test]
async fn it_is_used_once_by_one_of_many() {
    let w = world().await;
    let r = w.asked(1).await;
    assert!(!w.approvals.take(r.id, "early").await.unwrap(), "not approved yet");
    w.approve(r.id, w.bob).await.unwrap();

    let tries = (0..8).map(|i| {
        let approvals = w.approvals.clone();

        tokio::spawn(async move { approvals.take(r.id, &format!("s{i}")).await.unwrap() })
    });
    let mut won = 0;

    for t in tries.collect::<Vec<_>>() {
        won += u32::from(t.await.unwrap());
    }

    assert_eq!(won, 1);
    let used = w.approvals.get(r.id).await.unwrap();
    assert!(used.status == RequestStatus::Used && used.session.is_some());
    assert_eq!(w.approvals.find(&w.wanted()).await.unwrap(), None, "the next one asks again");
}

#[tokio::test]
async fn requests_end_unanswered_and_unused() {
    let w = world().await;
    let unanswered = w.asked(1).await;
    w.clock.advance(std::time::Duration::from_secs(30 * 60));
    assert!(w.approve(unanswered.id, w.bob).await.is_err(), "too late, even before the housekeeping");
    assert_eq!(unanswered.status_at(w.clock.now()), RequestStatus::Expired);

    let unused = w.asked(1).await;
    assert_ne!(unused.id, unanswered.id);
    w.approve(unused.id, w.bob).await.unwrap();
    w.clock.advance(std::time::Duration::from_secs(10 * 60));
    assert!(!w.approvals.take(unused.id, "late").await.unwrap());

    let ended = w.approvals.sweep().await.unwrap();
    assert_eq!(ended.len(), 2);
    assert!(ended.iter().all(|r| r.status == RequestStatus::Expired));
    assert!(w.approvals.sweep().await.unwrap().is_empty());
    assert_eq!(
        w.alarms(),
        [
            "+ ann asks for a command as `root` on lab-a",
            "+ ann asks for a command as `root` on lab-a",
            "- approved",
            "- nobody answered in time",
            "- nobody answered in time",
        ]
    );
}

#[tokio::test]
async fn the_requester_and_their_service_accounts_never_decide() {
    let w = world().await;
    let (robot, other_robot) = (UserId::new(), UserId::new());

    for (id, name, owner) in [(robot, "robot", w.ann), (other_robot, "robot-2", w.bob)] {
        let account = ServiceAccount {
            user_id: id,
            owner_id: owner,
            description: String::new(),
            created_by: "test".into(),
            created_at: Timestamp(0),
        };
        w.store.create_service_account(&person(id, name), &account).await.unwrap();
    }

    let r = w.asked(1).await;
    let why = |r: RemoteRequest, u| {
        let approvals = w.approvals.clone();
        async move { approvals.not_theirs(&r, u).await.unwrap() }
    };
    assert_eq!(why(r.clone(), w.ann).await, Some(NotYours::Requester));
    assert_eq!(why(r.clone(), robot).await, Some(NotYours::ServiceAccount));
    assert_eq!(why(r.clone(), other_robot).await, Some(NotYours::ServiceAccount));
    assert_eq!(why(r.clone(), w.bob).await, None);

    // Asked by a service account: its owner cannot wave it through.
    let mut from_robot = w.new_request(1, None);
    from_robot.wanted.requester = robot;
    let (r, _) = w.approvals.ask(from_robot).await.unwrap();
    assert_eq!(why(r.clone(), w.ann).await, Some(NotYours::Owner));
    assert_eq!(why(r, w.bob).await, None);
}

#[tokio::test]
async fn two_approvers_are_two_people_and_one_no_ends_it() {
    let w = world().await;
    let r = w.asked(2).await;
    assert_eq!(w.approve(r.id, w.bob).await.unwrap().status, RequestStatus::Pending);
    assert!(w.approve(r.id, w.bob).await.is_err(), "one person counts once");
    assert_eq!(w.approve(r.id, w.eve).await.unwrap().status, RequestStatus::Approved);

    let mut again = w.new_request(2, None);
    again.wanted.account = "app".into();
    let (r, _) = w.approvals.ask(again).await.unwrap();
    w.approve(r.id, w.bob).await.unwrap();
    let denied = w.approvals.decide(r.id, w.eve, false, Some("not today")).await.unwrap();
    assert_eq!(denied.status, RequestStatus::Denied);
    assert!(!w.approvals.take(r.id, "s").await.unwrap());
}

#[tokio::test]
async fn a_group_need_is_met_by_its_members_only() {
    let w = world().await;
    let group = Group {
        id: GroupId::new(),
        name: "dba".into(),
        description: String::new(),
        created_by: "test".into(),
        created_at: Timestamp(0),
    };
    w.store.create_group(&group).await.unwrap();
    w.store.add_member(group.id, w.eve, Timestamp(0)).await.unwrap();

    let mut new = w.new_request(1, Some(group.id));
    let (r, _) = w.approvals.ask(new.clone()).await.unwrap();
    assert_eq!(w.approvals.not_theirs(&r, w.bob).await.unwrap(), Some(NotYours::Group));
    assert_eq!(w.approvals.not_theirs(&r, w.eve).await.unwrap(), None);
    assert_eq!(w.approve(r.id, w.eve).await.unwrap().status, RequestStatus::Approved);

    // One from the group and one from anybody: two rules, two needs.
    new.wanted.account = "app".into();
    new.needs.push(Need { rule: "two eyes".into(), approvers: 2, group: None });
    let (r, _) = w.approvals.ask(new).await.unwrap();
    assert_eq!(w.approve(r.id, w.eve).await.unwrap().status, RequestStatus::Pending);
    assert_eq!(w.approve(r.id, w.bob).await.unwrap().status, RequestStatus::Approved);

    // The rules changed since: what was approved is not enough any more.
    let stricter = [Need { rule: "three".into(), approvers: 3, group: None }];
    assert!(!w.approvals.covers(&r, &stricter).await.unwrap());
}

#[tokio::test]
async fn the_same_request_waits_once_and_can_be_taken_back() {
    let w = world().await;
    let (first, new) = w.approvals.ask(w.new_request(1, None)).await.unwrap();
    assert!(new);
    let (second, new) = w.approvals.ask(w.new_request(1, None)).await.unwrap();
    assert!(!new && second.id == first.id);

    w.approvals.cancel(&first).await.unwrap();
    assert!(w.approvals.cancel(&first).await.is_err());
    assert!(w.approve(first.id, w.bob).await.is_err());

    for i in 0..20 {
        let mut n = w.new_request(1, None);
        n.wanted.account = format!("a{i}");
        w.approvals.ask(n).await.unwrap();
    }

    assert!(matches!(w.approvals.ask(w.new_request(1, None)).await, Err(DomainError::Conflict(_))));
}

#[tokio::test]
async fn break_glass_stays_open_until_somebody_else_reviews_it() {
    let w = world().await;
    let entry = BreakGlass {
        session: "s1".into(),
        workspace_id: w.workspace,
        server_id: w.node,
        user_id: w.ann,
        account: "root".into(),
        kind: RequestKind::Shell,
        command: None,
        reason: "the site is down".into(),
        at: w.clock.now(),
        reviewed_by: None,
        reviewed_at: None,
        note: None,
    };
    w.approvals.broke_glass(&entry).await.unwrap();
    let open = || async { w.approvals.repository().break_glass(true, 10).await.unwrap().len() };
    assert_eq!(open().await, 1);

    assert!(matches!(w.approvals.review("s1", w.ann, "fine").await, Err(DomainError::Denied(_))));
    assert!(w.approvals.review("s1", w.bob, " ").await.is_err(), "a review says something");
    let done = w.approvals.review("s1", w.bob, "seen, was needed").await.unwrap();
    assert_eq!((done.reviewed_by, open().await), (Some(w.bob), 0));
    assert!(w.approvals.review("s1", w.eve, "again").await.is_err());
    assert_eq!(w.alarms(), ["+ ann used break-glass for a shell as `root` on lab-a", "- reviewed"]);
}

#[tokio::test]
async fn the_times_can_be_set() {
    let w = world().await;
    w.approvals.set_times(ApprovalTimes { answer_minutes: 5, use_minutes: 2 }).await.unwrap();
    assert!(w.approvals.set_times(ApprovalTimes { answer_minutes: 0, use_minutes: 2 }).await.is_err());
    let r = w.asked(1).await;
    assert_eq!(r.expires_at.0 - r.created_at.0, 5 * MIN);
    let r = w.approve(r.id, w.bob).await.unwrap();
    assert_eq!(r.expires_at.0 - w.clock.now().0, 2 * MIN);
}
