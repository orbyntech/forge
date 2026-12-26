//! Migration 0020: the fields the redesigned console reads and edits
//! (environment flags, cluster region, project owner and colour, session
//! activity) and deleting a person account.

use forge_core::model::*;
use forge_core::ports::*;
use forge_core::*;
use forge_store::Store;

async fn store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();

    (s, dir)
}

fn person(name: &str) -> User {
    User {
        id: UserId::new(),
        username: Some(name.into()),
        email: None,
        display_name: name.into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    }
}

fn session(user: UserId, hash: &str, at: i64) -> Session {
    Session {
        id_hash: hash.into(),
        user_id: user,
        kind: SessionKind::Web,
        csrf_hash: None,
        refresh_hash: None,
        mfa: false,
        created_at: Timestamp(at),
        expires_at: Timestamp(at + 1_000_000),
        connection_id: None,
    }
}

async fn workspace(s: &Store) -> Workspace {
    let ws = Workspace {
        id: WorkspaceId::new(),
        name: "Acme".into(),
        slug: format!("acme-{}", WorkspaceId::new()),
        created_at: Timestamp(1),
    };
    s.create_workspace(&ws).await.unwrap();

    ws
}

#[tokio::test]
async fn environment_flags_cluster_region_and_project_details_round_trip() {
    let (s, _d) = store().await;
    let ws = workspace(&s).await;
    let cluster = Cluster {
        id: ClusterId::new(),
        workspace_id: ws.id,
        name: "main".into(),
        description: String::new(),
        environment_id: None,
        abbr: String::new(),
        icon: None,
        mode: Default::default(),
        region: None,
        created_at: Timestamp(1),
    };
    s.create_cluster(&cluster).await.unwrap();
    s.set_cluster_region(cluster.id, Some("eu-west")).await.unwrap();
    assert_eq!(s.get_cluster(cluster.id).await.unwrap().region.as_deref(), Some("eu-west"));
    s.set_cluster_region(cluster.id, None).await.unwrap();
    assert_eq!(s.get_cluster(cluster.id).await.unwrap().region, None);
    assert!(matches!(s.set_cluster_region(ClusterId::new(), None).await, Err(DomainError::NotFound(_))));

    let mut env = Environment {
        id: EnvironmentId::new(),
        workspace_id: ws.id,
        project_id: None,
        cluster_id: Some(cluster.id),
        name: "prod".into(),
        protected: false,
        created_at: Timestamp(1),
    };
    s.create_environment(&env).await.unwrap();
    env.protected = true;
    s.save_environment_flags(&env).await.unwrap();
    assert_eq!(s.get_environment(env.id).await.unwrap(), env);

    let mut project = Project {
        id: ProjectId::new(),
        workspace_id: ws.id,
        name: "shop".into(),
        description: String::new(),
        owner: Some("web team".into()),
        color: Some(ProjectColor::Teal),
        created_at: Timestamp(1),
    };
    s.create_project(&project).await.unwrap();
    assert_eq!(s.get_project(project.id).await.unwrap(), project);
    project.owner = None;
    project.color = Some(ProjectColor::Red);
    s.update_project(&project).await.unwrap();
    assert_eq!(s.get_project(project.id).await.unwrap(), project);
}

#[tokio::test]
async fn session_activity_is_listed_and_marks_the_user_active() {
    let (s, _d) = store().await;
    let u = person("ada");
    s.create_user(&u).await.unwrap();
    s.create_session(&session(u.id, "h1", 10)).await.unwrap();
    s.create_session(&session(u.id, "h2", 20)).await.unwrap();
    assert!(s.last_active().await.unwrap().is_empty(), "nobody was active yet");

    let seen = SessionActivity {
        last_seen: Some(Timestamp(30)),
        user_agent: Some("forge-test".into()),
        ip: Some("192.0.2.7".into()),
    };
    s.touch_session("h1", u.id, &seen).await.unwrap();

    let listed = s.list_user_sessions(u.id).await.unwrap();
    let hashes: Vec<&str> = listed.iter().map(|(x, _)| x.id_hash.as_str()).collect();
    assert_eq!(hashes, ["h2", "h1"], "newest first");
    assert_eq!(listed[1].1, seen);
    assert_eq!(listed[0].1, SessionActivity::default());
    assert_eq!(s.last_active().await.unwrap().get(&u.id), Some(&Timestamp(30)));
}

#[tokio::test]
async fn people_are_disabled_and_deleted_with_what_only_they_hold() {
    let (s, _d) = store().await;
    let u = person("bob");
    s.create_user(&u).await.unwrap();
    s.create_session(&session(u.id, "h1", 10)).await.unwrap();
    s.create_binding(&RoleBinding {
        id: RoleBindingId::new(),
        user_id: u.id,
        role: Role::Developer,
        scope: EntityRef::platform(),
        created_at: Timestamp(1),
    })
    .await
    .unwrap();

    assert!(s.set_user_disabled(u.id, true).await.unwrap());
    assert!(s.get_user(u.id).await.unwrap().disabled);
    assert!(!s.set_user_disabled(UserId::new(), true).await.unwrap(), "no such person");

    s.delete_user(u.id).await.unwrap();
    assert!(matches!(s.get_user(u.id).await, Err(DomainError::NotFound(_))));
    assert!(s.get_session("h1").await.unwrap().is_none());
    assert!(s.list_bindings_for_user(u.id).await.unwrap().is_empty());
    assert!(matches!(s.delete_user(u.id).await, Err(DomainError::NotFound(_))));
}

#[tokio::test]
async fn deleting_a_service_account_never_touches_a_person() {
    let (s, _d) = store().await;
    let u = person("dave");
    s.create_user(&u).await.unwrap();
    s.create_session(&session(u.id, "h1", 10)).await.unwrap();

    assert!(matches!(s.delete_service_account(u.id).await, Err(DomainError::NotFound(_))));
    assert!(s.get_user(u.id).await.is_ok());
    assert!(s.get_session("h1").await.unwrap().is_some(), "the refused delete took nothing");
}

/// Every foreign key to `users(id)` in the schema is either cascading or
/// handled by the person delete (blocked with a clear conflict, or deleted
/// with the account), so a delete never fails with a foreign-key error.
#[tokio::test]
async fn every_reference_to_a_user_is_handled_by_the_delete() {
    use sqlx::Row;

    let (s, _d) = store().await;
    let rows = sqlx::query(
        "SELECT m.name AS tbl, p.\"from\" AS col, p.on_delete AS on_delete \
         FROM sqlite_master m JOIN pragma_foreign_key_list(m.name) p \
         WHERE m.type = 'table' AND p.\"table\" = 'users'",
    )
    .fetch_all(s.pool())
    .await
    .unwrap();
    assert!(!rows.is_empty(), "the schema has references to users");
    let handled = forge_store::handled_user_references();

    for r in rows {
        let (table, column, on_delete): (String, String, String) = (r.get("tbl"), r.get("col"), r.get("on_delete"));
        let covered =
            on_delete.eq_ignore_ascii_case("CASCADE") || handled.iter().any(|(t, c)| *t == table && *c == column);
        assert!(covered, "{table}.{column} references users(id) but the person delete does not handle it");
    }
}

#[tokio::test]
async fn a_person_with_keys_is_deleted_and_a_group_member_is_refused_clearly() {
    use forge_core::permissions::{Group, PermissionRepository};

    let (s, _d) = store().await;
    let u = person("carol");
    s.create_user(&u).await.unwrap();
    let key = ApiKey {
        id: "k1".into(),
        user_id: u.id,
        name: "ci".into(),
        prefix: "fk_k1".into(),
        secret_hash: "h".into(),
        expires_at: None,
        last_used_at: None,
        created_at: Timestamp(1),
        elevated: false,
        restrictions: None,
    };
    s.create_api_key(&key).await.unwrap();
    let g = Group {
        id: GroupId::new(),
        name: "ops".into(),
        description: String::new(),
        created_by: "t".into(),
        created_at: Timestamp(1),
    };
    s.create_group(&g).await.unwrap();
    s.add_member(g.id, u.id, Timestamp(2)).await.unwrap();

    match s.delete_user(u.id).await {
        Err(DomainError::Conflict(m)) => assert!(m.contains("access groups"), "{m}"),
        other => panic!("{other:?}"),
    }

    s.remove_member(g.id, u.id).await.unwrap();
    s.delete_user(u.id).await.unwrap();
    assert!(s.list_api_keys(u.id).await.unwrap().is_empty());
}
