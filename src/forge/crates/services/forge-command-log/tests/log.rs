//! The command log over a real store.
#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use forge_command_log::{CommandLog, NewTerminal, Places, Placing, Reported};
use forge_core::command_log::{
    CommandLogFilter, CommandLogRepository, ContainerIdentity, ContainerLookup, SessionKind, TerminalCommand,
    TerminalSession, TerminalWatcher,
};
use forge_core::model::*;
use forge_core::ports::{ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::*;
use forge_store::Store;

#[derive(Debug)]
struct Noon;

impl Clock for Noon {
    fn now(&self) -> Timestamp {
        Timestamp(1_000)
    }
}

/// Answers for one container; any other is not known.
#[derive(Debug)]
struct Docker(ContainerIdentity);

#[async_trait]
impl ContainerLookup for Docker {
    async fn identify(&self, _: ServerId, container: &str) -> DomainResult<ContainerIdentity> {
        if container == "abc" { Ok(self.0.clone()) } else { Err(DomainError::NotFound(container.into())) }
    }
}

/// What the alert rules were told.
#[derive(Debug, Default)]
struct Rules {
    opened: Mutex<Vec<TerminalSession>>,
    ran: Mutex<Vec<(TerminalSession, Vec<TerminalCommand>)>>,
}

#[async_trait]
impl TerminalWatcher for Rules {
    async fn opened(&self, s: &TerminalSession) -> DomainResult<()> {
        self.opened.lock().unwrap().push(s.clone());
        Ok(())
    }

    async fn ran(&self, s: &TerminalSession, commands: &[TerminalCommand]) -> DomainResult<()> {
        self.ran.lock().unwrap().push((s.clone(), commands.to_vec()));
        Ok(())
    }
}

struct Env {
    store: Arc<Store>,
    rules: Arc<Rules>,
    ws: WorkspaceId,
    node: ServerId,
    dir: tempfile::TempDir,
}

/// A node with the service `shop` in `production` and `api` in `staging`.
async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let ws = Workspace { id: WorkspaceId::new(), name: "Acme".into(), slug: "acme".into(), created_at: Timestamp(1) };
    store.create_workspace(&ws).await.unwrap();
    let node = Server {
        id: ServerId::new(),
        workspace_id: ws.id,
        environment_id: None,
        cluster_id: None,
        role: NodeRole::Worker,
        display_name: None,
        hostname: "lab-a".into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(1),
    };
    store.create_server(&node).await.unwrap();

    for (environment, service) in [("production", "shop"), ("staging", "api")] {
        let e = Environment {
            id: EnvironmentId::new(),
            workspace_id: ws.id,
            cluster_id: None,
            project_id: None,
            name: environment.into(),
            protected: false,
            created_at: Timestamp(1),
        };
        store.create_environment(&e).await.unwrap();
        let s = Service {
            id: ServiceId::new(),
            workspace_id: ws.id,
            environment_id: e.id,
            name: service.into(),
            runtime: Runtime::Container.into(),
            spec: Default::default(),
            env: vec![],
            created_by: Principal::User(UserId::new()),
            created_at: Timestamp(1),
            updated_at: Timestamp(1),
            version: 0,
            source: String::new(),
            secrets_changed_at: None,
            adopted_from: None,
            adopted_id: None,
        };
        store.put_service(&s).await.unwrap();
        store
            .put_instance(&ServiceInstance {
                service_id: s.id,
                server_id: node.id,
                role: InstanceRole::Active,
                status: InstanceStatus::Deployed,
                state: None,
                observed_at: None,
                last_job_id: None,
                last_error: None,
                updated_at: Timestamp(1),
                desired: InstanceDesired::Running,
                deployed_release: None,
                exit_code: None,
            })
            .await
            .unwrap();
    }

    Env { store, rules: Arc::default(), ws: ws.id, node: node.id, dir }
}

impl Env {
    fn log(&self, app: &str) -> Arc<CommandLog> {
        let c = ContainerIdentity { name: "shop-1".into(), app: Some(app.into()), stack: None };

        Arc::new(CommandLog {
            log: self.store.clone(),
            places: Places {
                servers: self.store.clone(),
                services: self.store.clone(),
                stacks: self.store.clone(),
                tenancy: self.store.clone(),
                nodes: self.store.clone(),
            },
            containers: Arc::new(Docker(c)),
            watcher: self.rules.clone(),
            clock: Arc::new(Noon),
            recordings: common::recordings(self.store.clone(), self.dir.path(), Arc::new(Noon)),
            keep_days: 90,
            placing: Placing::default(),
        })
    }

    /// Opens a terminal and returns what the alert rules heard.
    async fn open(&self, log: &Arc<CommandLog>, id: &str, container: Option<&str>) -> TerminalSession {
        log.opened(NewTerminal {
            id: id.into(),
            workspace_id: self.ws,
            user_id: UserId::new(),
            person: "ann".into(),
            kind: if container.is_some() { SessionKind::Container } else { SessionKind::Terminal },
            client: "console",
            server_id: self.node,
            login: "root".into(),
            container: container.map(str::to_owned),
            recorded: true,
            source_ip: None,
            login_grant: None,
            approval: None,
            sent: None,
        })
        .await;

        for _ in 0..500 {
            if let Some(s) = self.rules.opened.lock().unwrap().iter().find(|s| s.id == id) {
                return s.clone();
            }

            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!("the rules never heard of {id}");
    }
}

fn places(s: &TerminalSession) -> (Vec<&str>, Option<&str>) {
    (s.environments.iter().map(|e| e.name.as_str()).collect(), s.service.as_ref().map(|x| x.name.as_str()))
}

fn command(session: &str, seq: u64, at: i64) -> Reported {
    Reported {
        run: "r".into(),
        seq,
        session: session.into(),
        at: Timestamp(at),
        command: format!("c{seq}"),
        directory: "/".into(),
        account: "root".into(),
        typed: true,
        truncated: false,
        skipped: 0,
    }
}

#[tokio::test]
async fn a_terminal_is_filed_where_it_gives_access() {
    let e = env().await;
    let log = e.log("production/shop");
    assert_eq!(places(&e.open(&log, "node", None).await), (vec!["production", "staging"], None));

    let s = e.open(&log, "ours", Some("abc")).await;
    assert_eq!((places(&s), s.container.as_deref()), ((vec!["production"], Some("shop")), Some("shop-1")));
    assert_eq!(e.store.get_session("ours").await.unwrap(), Some(s));

    // Not known, or a label for something that does not run here: every
    // environment of the node, so an alert fires rather than misses.
    assert_eq!(places(&e.open(&log, "gone", Some("xyz")).await), (vec!["production", "staging"], None));
    let claimed = e.log("staging/shop");
    assert_eq!(places(&e.open(&claimed, "claimed", Some("abc")).await), (vec!["production", "staging"], None));
}

#[tokio::test]
async fn commands_count_once_and_only_from_their_own_node() {
    let e = env().await;
    let log = e.log("production/shop");
    e.open(&log, "a", None).await;
    log.received(e.node, vec![command("a", 1, 1_000), command("a", 2, 9_999), command("other", 1, 1_000)]).await;
    log.received(e.node, vec![command("a", 2, 9_999), command("a", 3, 1)]).await;
    log.received(ServerId::new(), vec![command("a", 4, 1_000)]).await;

    // The end of the terminal: two commands nobody could read.
    log.received(e.node, vec![Reported { command: String::new(), skipped: 2, ..command("a", 5, 2) }]).await;

    let ran = e.rules.ran.lock().unwrap().clone();
    let told: Vec<&str> = ran.iter().flat_map(|(_, c)| c.iter().map(|c| c.command.as_str())).collect();
    assert_eq!(told, ["c1", "c2", "c3"], "each once, none from another node");
    assert!(ran.iter().flat_map(|(_, c)| c).all(|c| c.at == Timestamp(1_000)), "within the terminal's time");
    let kept = e.store.commands(&CommandLogFilter::default(), 10).await.unwrap();
    assert_eq!((kept.len(), kept.iter().map(|r| r.command.skipped).sum::<u32>()), (4, 2));
}
