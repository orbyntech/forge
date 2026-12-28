//! Login grants against the real store.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap is fine in test code (CLAUDE.md)"
)]

use std::sync::Arc;

use forge_core::login_grants::*;
use forge_core::model::{AgentStatus, NodeRole, Server, User, Workspace};
use forge_core::permissions::{Group, PermissionRepository};
use forge_core::ports::{ServerRepository, SettingsRepository, TenancyRepository, UserRepository};
use forge_core::tags::FactsRepository;
use forge_core::*;
use forge_remote_policy::{Login, LoginPolicy, LoginPorts};
use forge_store::Store;
use serde_json::json;

struct World {
    policy: LoginPolicy,
    store: Store,
    clock: Arc<ManualClock>,
    workspace: WorkspaceId,
    user: UserId,
    nodes: [ServerId; 2],
    _dir: tempfile::TempDir,
}

async fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let clock = Arc::new(ManualClock::new(Timestamp(1_000)));
    let workspace = WorkspaceId::new();
    let ws = Workspace { id: workspace, name: "Default".into(), slug: "default".into(), created_at: Timestamp(0) };
    store.create_workspace(&ws).await.unwrap();
    let user = UserId::new();
    store.create_user(&person(user, "ann")).await.unwrap();
    let nodes = [ServerId::new(), ServerId::new()];

    for (i, id) in nodes.into_iter().enumerate() {
        store.create_server(&server(id, workspace, &format!("lab-{i}"))).await.unwrap();
        let facts = json!({
            "login_accounts": ["root", "dev", "ops"],
            "privileged_accounts": [{ "name": "ops", "why": ["sudo"] }],
        });
        store.put_facts(id, &facts, Timestamp(1)).await.unwrap();
    }

    let shared = Arc::new(store.clone());
    let policy = LoginPolicy::new(LoginPorts {
        grants: shared.clone(),
        settings: shared.clone(),
        resolver: shared.clone(),
        facts: shared,
        clock: clock.clone(),
    });

    World { policy, store, clock, workspace, user, nodes, _dir: dir }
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

fn server(id: ServerId, workspace_id: WorkspaceId, name: &str) -> Server {
    Server {
        id,
        workspace_id,
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: name.into(),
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

fn grant(grantee: Grantee, scope: EntityRef, accounts: &[&str]) -> LoginGrant {
    LoginGrant {
        id: LoginGrantId::new(),
        grantee,
        scope,
        accounts: accounts.iter().map(|a| (*a).to_owned()).collect(),
        any_account: false,
        default_account: accounts.first().map(|a| (*a).to_owned()),
        commands: vec![],
        ssh_tunnel: false,
        expires_at: None,
        created_by: "test".into(),
        created_at: Timestamp(0),
    }
}

impl World {
    async fn shell(&self, node: usize, account: &str) -> Result<Option<LoginGrantId>, LoginRefusal> {
        let login = Login { user: self.user, server: self.nodes[node], account, want: LoginUse::Shell };

        self.policy.check(&login).await.unwrap().map_err(|r| r.reason)
    }
}

#[tokio::test]
async fn a_new_installation_refuses_and_names_what_is_allowed() {
    let w = world().await;
    let node = EntityRef::server(w.nodes[0]);
    w.store.add_login_grant(&grant(Grantee::User(w.user), node, &["dev"])).await.unwrap();
    assert_eq!(w.policy.mode().await.unwrap(), GrantMode::Enforce);
    assert!(w.shell(0, "dev").await.unwrap().is_some());
    assert_eq!(w.shell(1, "dev").await, Err(LoginRefusal::AccountNotGranted), "the grant is for one node");

    let root = Login { user: w.user, server: w.nodes[0], account: "root", want: LoginUse::Shell };
    let refused = w.policy.check(&root).await.unwrap().unwrap_err();
    assert_eq!(refused.to_string(), "you may not use the account `root` on this node. You may use: dev");
    assert!(w.store.login_findings(10).await.unwrap().is_empty(), "refused, not reported");
    assert!(!w.policy.still(&root).await);
}

#[tokio::test]
async fn reporting_lets_everybody_through_and_counts() {
    let w = world().await;
    w.policy.set_mode(GrantMode::Report).await.unwrap();

    for _ in 0..3 {
        assert_eq!(w.shell(0, "root").await, Ok(None));
    }

    let root = Login { user: w.user, server: w.nodes[0], account: "root", want: LoginUse::Shell };
    assert!(w.policy.still(&root).await, "an open session goes on, and is not counted again");
    let found = w.store.login_findings(10).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].count, found[0].account.as_str()), (3, "root"));

    w.policy.set_mode(GrantMode::Enforce).await.unwrap();
    assert!(!w.policy.still(&root).await, "turning enforcement on ends what is not granted");
    assert!(w.store.login_findings(10).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_group_grant_counts_for_members_and_ends_with_membership_and_time() {
    let w = world().await;
    let group = Group {
        id: GroupId::new(),
        name: "ops".into(),
        description: String::new(),
        created_by: "test".into(),
        created_at: Timestamp(0),
    };
    w.store.create_group(&group).await.unwrap();
    let ws = EntityRef::workspace(w.workspace);
    let g = LoginGrant { expires_at: Some(Timestamp(5_000)), ..grant(Grantee::Group(group.id), ws, &["root"]) };
    w.store.add_login_grant(&g).await.unwrap();
    assert!(w.shell(0, "root").await.is_err(), "not a member yet");

    w.store.add_member(group.id, w.user, Timestamp(1)).await.unwrap();
    assert_eq!(w.shell(1, "root").await, Ok(Some(g.id)), "the workspace covers every node");

    w.clock.set(Timestamp(5_000));
    assert!(w.shell(0, "root").await.is_err(), "expired");
    w.clock.set(Timestamp(4_000));
    w.store.delete_group(group.id).await.unwrap();
    assert!(w.store.login_grants().await.unwrap().is_empty(), "grants go with the group");
}

#[tokio::test]
async fn the_closest_grant_names_the_default() {
    let w = world().await;
    let me = Grantee::User(w.user);
    let any =
        LoginGrant { any_account: true, default_account: None, ..grant(me, EntityRef::workspace(w.workspace), &[]) };
    w.store.add_login_grant(&LoginGrant { default_account: Some("dev".into()), ..any }).await.unwrap();
    w.store.add_login_grant(&grant(me, EntityRef::server(w.nodes[1]), &["root"])).await.unwrap();
    let got = w.policy.access(w.user, &w.nodes).await.unwrap();
    assert_eq!((got[0].accounts.clone(), got[0].default_account.as_deref()), (vec!["dev".to_owned()], Some("dev")));
    assert_eq!(got[1].accounts, ["dev", "root"]);
    assert_eq!(got[1].default_account.as_deref(), Some("root"));
    assert!(got[0].shell && got[0].commands.is_empty());
}

/// The migration: an installation with people in it reports first.
#[tokio::test]
async fn the_setting_decides_the_mode() {
    let w = world().await;
    w.store.put_setting(MODE_SETTING, "report", Timestamp(0)).await.unwrap();
    assert_eq!(w.policy.mode().await.unwrap(), GrantMode::Report);
}
