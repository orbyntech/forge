//! Jobs resolved in a batch get the same ancestry as one at a time, and a
//! job whose resource is gone resolves in neither.

use forge_core::model::*;
use forge_core::ports::*;
use forge_core::*;
use forge_store::Store;
use serde_json::json;

fn server(ws: WorkspaceId, host: &str) -> Server {
    Server {
        role: NodeRole::Worker,
        display_name: None,
        id: ServerId::new(),
        workspace_id: ws,
        environment_id: None,
        cluster_id: None,
        hostname: host.into(),
        os: "linux".into(),
        arch: "x86_64".into(),
        agent_version: "0".into(),
        status: AgentStatus::Online,
        last_seen_at: None,
        cert_serial: None,
        cert_not_after: None,
        drained: false,
        created_at: Timestamp(1),
    }
}

async fn workspace(s: &Store, name: &str) -> WorkspaceId {
    let ws = Workspace { id: WorkspaceId::new(), name: name.into(), slug: name.into(), created_at: Timestamp(1) };
    s.create_workspace(&ws).await.unwrap();

    ws.id
}

async fn environment(s: &Store, ws: WorkspaceId, project: Option<ProjectId>, name: &str) -> EnvironmentId {
    let env = Environment {
        id: EnvironmentId::new(),
        workspace_id: ws,
        cluster_id: None,
        project_id: project,
        name: name.into(),
        protected: false,
        created_at: Timestamp(1),
    };
    s.create_environment(&env).await.unwrap();

    env.id
}

async fn service(s: &Store, ws: WorkspaceId, env: EnvironmentId) -> ServiceId {
    let app = Service {
        id: ServiceId::new(),
        workspace_id: ws,
        environment_id: env,
        name: "api".into(),
        runtime: ServiceRuntime::from_name("service"),
        spec: json!({}),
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
    s.put_service(&app).await.unwrap();

    app.id
}

/// A job on `resource`; `ws` is the workspace stored with it.
async fn job_on(s: &Store, resource: EntityRef, ws: WorkspaceId) -> EntityRef {
    let new = NewJob {
        kind: "test.kind".into(),
        workspace_id: Some(ws),
        resource,
        principal: Principal::User(UserId::new()),
        context: AuthzContext::default(),
        idempotency_key: None,
        payload: json!({}),
        max_attempts: 1,
    };
    let (job, _) = s.insert_job(new, Timestamp(1)).await.unwrap();

    EntityRef::new(EntityKind::Job, job.id)
}

/// An entity with its ancestors, or a node of the graph with its parents.
type Related = (String, Vec<String>);

/// The graph with every list sorted: the order carries no meaning.
fn normal(r: &ResourceRef) -> (Related, Vec<Related>) {
    let texts = |v: &[EntityRef]| {
        let mut t: Vec<String> = v.iter().map(ToString::to_string).collect();
        t.sort();

        t
    };
    let mut parents: Vec<_> = r.parents.iter().map(|(e, ps)| (e.to_string(), texts(ps))).collect();
    parents.sort();

    ((r.entity.to_string(), texts(&r.ancestors)), parents)
}

#[tokio::test]
async fn resolve_many_matches_resolve_for_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let (ws, other) = (workspace(&s, "acme").await, workspace(&s, "other").await);
    let project = Project {
        id: ProjectId::new(),
        workspace_id: ws,
        name: "shop".into(),
        description: String::new(),
        owner: None,
        color: None,
        created_at: Timestamp(1),
    };
    s.create_project(&project).await.unwrap();
    let env = environment(&s, ws, Some(project.id), "prod").await;
    let cluster = Cluster {
        id: ClusterId::new(),
        workspace_id: ws,
        name: "edge".into(),
        description: String::new(),
        environment_id: None,
        abbr: String::new(),
        region: None,
        icon: None,
        mode: Default::default(),
        created_at: Timestamp(1),
    };
    s.create_cluster(&cluster).await.unwrap();
    let (clustered, plain, foreign) = (server(ws, "lab-a"), server(ws, "lab-b"), server(other, "lab-c"));

    for x in [&clustered, &plain, &foreign] {
        s.create_server(x).await.unwrap();
    }

    s.assign_server(clustered.id, Some(cluster.id), Some(env)).await.unwrap();
    let app = service(&s, ws, env).await;
    let gone = EntityRef::new(EntityKind::Service, ServiceId::new());
    let inner = job_on(&s, EntityRef::server(plain.id), ws).await;

    let resolves = [
        EntityRef::server(clustered.id),
        EntityRef::server(clustered.id),
        EntityRef::server(plain.id),
        EntityRef::server(foreign.id),
        EntityRef::new(EntityKind::Service, app),
        EntityRef::new(EntityKind::Environment, env),
        EntityRef::new(EntityKind::Project, project.id),
        EntityRef::new(EntityKind::Workspace, ws),
        EntityRef::new(EntityKind::Cluster, cluster.id),
        EntityRef::platform(),
        inner,
    ];
    let mut jobs = Vec::new();

    for target in &resolves {
        jobs.push(job_on(&s, target.clone(), ws).await);
    }

    // The workspace stored with these jobs exists; it must not help them.
    jobs.push(job_on(&s, gone, ws).await);
    jobs.push(job_on(&s, EntityRef::server(ServerId::new()), ws).await);
    jobs.push(EntityRef::new(EntityKind::Job, JobId::new()));
    jobs.push(EntityRef::new(EntityKind::Job, "not-an-id"));

    let many = s.resolve_many(&jobs).await;
    assert_eq!(many.len(), jobs.len());

    for (i, (job, batch)) in jobs.iter().zip(many).enumerate() {
        match (s.resolve(job).await, batch) {
            (Ok(one), Ok(batch)) => {
                assert!(i < resolves.len(), "row {i} must not resolve");
                assert_eq!(normal(&one), normal(&batch), "row {i}");
            }
            (Err(one), Err(batch)) => {
                assert!(i >= resolves.len(), "row {i}: {one}");
                assert_eq!(std::mem::discriminant(&one), std::mem::discriminant(&batch), "row {i}: {one} / {batch}");
            }
            (one, batch) => panic!("row {i}: single {:?} vs batch {:?}", one.is_ok(), batch.is_ok()),
        }
    }
}

/// More jobs than one statement asks for.
#[tokio::test]
async fn a_long_batch_of_jobs_keeps_its_order() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let ws = workspace(&s, "acme").await;
    let nodes = [server(ws, "lab-a"), server(ws, "lab-b"), server(ws, "lab-c")];
    let mut jobs = Vec::new();

    for n in &nodes {
        s.create_server(n).await.unwrap();
    }

    for i in 0..450 {
        jobs.push(job_on(&s, EntityRef::server(nodes[i % 3].id), ws).await);
    }

    for (i, r) in s.resolve_many(&jobs).await.into_iter().enumerate() {
        let r = r.unwrap();
        assert_eq!((&r.entity, &r.ancestors[0]), (&jobs[i], &EntityRef::server(nodes[i % 3].id)));
    }
}
