//! Which environments a node belongs to: its own, and those of what runs on it.

use forge_core::model::*;
use forge_core::node_environments::NodeEnvironments;
use forge_core::ports::*;
use forge_core::stacks::{Stack, StackKind, StackNode, StackRepository, StackRevision};
use forge_core::*;
use forge_store::Store;

struct Fleet {
    store: Store,
    ws: WorkspaceId,
    cluster: ClusterId,
    _dir: tempfile::TempDir,
}

async fn fleet(mode: ClusterMode) -> Fleet {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let ws = Workspace { id: WorkspaceId::new(), name: "Acme".into(), slug: "acme".into(), created_at: Timestamp(1) };
    store.create_workspace(&ws).await.unwrap();
    let cluster = Cluster {
        id: ClusterId::new(),
        workspace_id: ws.id,
        name: "shop".into(),
        description: String::new(),
        environment_id: None,
        abbr: String::new(),
        icon: None,
        region: None,
        mode,
        created_at: Timestamp(1),
    };
    store.create_cluster(&cluster).await.unwrap();

    Fleet { store, ws: ws.id, cluster: cluster.id, _dir: dir }
}

impl Fleet {
    async fn environment(&self, name: &str, protected: bool) -> EnvironmentId {
        let e = Environment {
            id: EnvironmentId::new(),
            workspace_id: self.ws,
            cluster_id: Some(self.cluster),
            project_id: None,
            name: name.into(),
            protected,
            created_at: Timestamp(1),
        };
        self.store.create_environment(&e).await.unwrap();

        e.id
    }

    async fn node(&self, hostname: &str, environment: Option<EnvironmentId>) -> ServerId {
        let node = Server {
            id: ServerId::new(),
            workspace_id: self.ws,
            environment_id: environment,
            cluster_id: Some(self.cluster),
            role: NodeRole::Worker,
            display_name: None,
            hostname: hostname.into(),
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
        self.store.create_server(&node).await.unwrap();

        node.id
    }

    async fn service(&self, environment: EnvironmentId, on: Option<ServerId>) {
        let s = Service {
            id: ServiceId::new(),
            workspace_id: self.ws,
            environment_id: environment,
            name: "web".into(),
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
        self.store.put_service(&s).await.unwrap();
        let Some(server_id) = on else { return };

        self.store
            .put_instance(&ServiceInstance {
                service_id: s.id,
                server_id,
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

    async fn names(&self, node: ServerId) -> Vec<(String, bool)> {
        self.store.environments_on(node).await.unwrap().into_iter().map(|e| (e.name, e.protected)).collect()
    }
}

#[tokio::test]
async fn what_runs_on_a_node_counts_like_its_own_environment() {
    let f = fleet(ClusterMode::Default).await;
    let (production, staging) = (f.environment("production", true).await, f.environment("staging", false).await);
    let tools = f.environment("tools", false).await;
    let (a, b, own) = (f.node("lab-a", None).await, f.node("lab-b", None).await, f.node("lab-c", Some(staging)).await);
    f.service(production, Some(a)).await;
    f.service(staging, Some(a)).await;

    let stack = Stack {
        id: StackId::new(),
        workspace_id: f.ws,
        environment_id: tools,
        name: "tools".into(),
        kind: StackKind::Compose,
        default_server: a,
        dir: None,
        revision: 1,
        deployed_revision: 0,
        env_sealed: None,
        env_keys: vec![],
        created_by: Principal::User(UserId::new()),
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    };
    let revision = StackRevision {
        stack_id: stack.id,
        revision: 1,
        content: "x".into(),
        sha256: "0".repeat(64),
        note: None,
        author: Principal::User(UserId::new()),
        created_at: Timestamp(1),
    };
    f.store.create_stack(&stack, &revision).await.unwrap();
    f.store
        .put_node(&StackNode {
            stack_id: stack.id,
            server_id: a,
            services: vec!["web".into()],
            selected: vec![],
            revision: 1,
            status: StackNodeStatus::Deployed,
            state: serde_json::json!([]),
            last_job_id: None,
            last_error: None,
            updated_at: Timestamp(5),
            images: None,
        })
        .await
        .unwrap();

    let named = |all: &[(&str, bool)]| all.iter().map(|(n, p)| ((*n).to_owned(), *p)).collect::<Vec<_>>();
    assert_eq!(f.names(a).await, named(&[("production", true), ("staging", false), ("tools", false)]));
    assert!(f.names(b).await.is_empty(), "nothing runs there");
    assert_eq!(f.names(own).await, named(&[("staging", false)]));
}

/// Swarm decides where something runs, and may move it at any time.
#[tokio::test]
async fn every_node_of_a_swarm_has_the_environments_of_its_cluster() {
    let f = fleet(ClusterMode::Swarm).await;
    let production = f.environment("production", true).await;
    f.environment("empty", true).await;
    f.service(production, None).await;
    let (a, b) = (f.node("lab-a", None).await, f.node("lab-b", None).await);

    for node in [a, b] {
        assert_eq!(f.names(node).await, [("production".to_owned(), true)]);
    }
}

#[tokio::test]
async fn nodes_that_serve_a_protected_environment_are_listed_at_once() {
    let f = fleet(ClusterMode::Default).await;
    let (production, staging) = (f.environment("production", true).await, f.environment("staging", false).await);
    let (a, b) = (f.node("lab-a", None).await, f.node("lab-b", None).await);
    let own = f.node("lab-c", Some(production)).await;
    f.service(production, Some(a)).await;
    f.service(staging, Some(b)).await;

    let mut expected = vec![a, own];
    expected.sort();
    let mut listed = f.store.protected_nodes().await.unwrap();
    listed.sort();
    assert_eq!(listed, expected);

    // Swarm may start it on any node of the cluster.
    let swarm = fleet(ClusterMode::Swarm).await;
    let production = swarm.environment("production", true).await;
    let node = swarm.node("lab-a", None).await;
    assert!(swarm.store.protected_nodes().await.unwrap().is_empty());
    swarm.service(production, None).await;
    assert_eq!(swarm.store.protected_nodes().await.unwrap(), vec![node]);
}
