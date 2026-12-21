//! MCP approvals and connections on both store engines (D-287, D-289).
//! The PostgreSQL runs need `FORGE_TEST_POSTGRES_URL`; CI's PostgreSQL job
//! sets it to a disposable database.

use forge_core::model::{AgentConnection, AgentMode, Approval, ApprovalStatus};
use forge_core::ports::{ApprovalRepository, ConnectorRepository, Queued};
use forge_core::{Timestamp, UserId};
use forge_store::Store;

/// The last migration before connection scopes (0021) and operation keys (0022).
const BEFORE_SCOPES: i64 = 20;

async fn user(store: &Store) -> UserId {
    let id = UserId::new();
    sqlx::query("INSERT INTO users (id, display_name, disabled, created_at) VALUES ($1, 'u', 0, 0)")
        .bind(id.to_string())
        .execute(store.pool())
        .await
        .unwrap();

    id
}

fn connection(id: &str, user: UserId) -> AgentConnection {
    AgentConnection {
        id: id.into(),
        user_id: user,
        client_id: "mcp_test".into(),
        client_name: "Test agent".into(),
        redirect_host: "127.0.0.1".into(),
        resource: "https://forge.example/mcp".into(),
        mode: AgentMode::Ask,
        scope: None,
        created_at: Timestamp(1),
        last_used_at: None,
        revoked_at: None,
    }
}

fn approval(id: &str, conn: &str, user: UserId, key: Option<&str>) -> Approval {
    Approval {
        id: id.into(),
        kind: "mcp.tool".into(),
        user_id: user,
        connection_id: Some(conn.into()),
        requester: "Test agent".into(),
        action: "forge_refresh_stack".into(),
        request: serde_json::json!({ "method": "POST", "uri": "/stacks/x/refresh", "arguments": { "stack": "x" } }),
        summary: "refresh".into(),
        mfa_required: false,
        status: ApprovalStatus::Pending,
        operation_key: key.map(str::to_owned),
        created_at: Timestamp(1_000),
        expires_at: Timestamp(i64::MAX / 2),
        decided_by: None,
        decided_at: None,
        result: None,
        error: None,
    }
}

/// Twenty racing inserts against a cap of 10: exactly 10 are created.
async fn cap_holds_under_a_race(store: &Store, tag: &str) {
    let u = user(store).await;
    let conn = format!("ac_race_{tag}");
    store.create_connection(&connection(&conn, u)).await.unwrap();
    let mut set = tokio::task::JoinSet::new();

    for i in 0..20 {
        let s = store.clone();
        let a = approval(&format!("ap_{conn}_{i}"), &conn, u, None);
        set.spawn(async move { s.create_approval_capped(&a, 10).await });
    }

    let mut created = 0;

    while let Some(r) = set.join_next().await {
        if matches!(r.unwrap(), Ok(Queued::Created)) {
            created += 1;
        }
    }

    assert_eq!(created, 10, "{tag}");
    assert_eq!(store.count_pending(&conn).await.unwrap(), 10, "{tag}");
}

/// Racing inserts with one operation key: one row, every caller sees it.
async fn one_key_one_row(store: &Store, tag: &str) {
    let u = user(store).await;
    let conn = format!("ac_key_{tag}");
    store.create_connection(&connection(&conn, u)).await.unwrap();
    let mut set = tokio::task::JoinSet::new();

    for i in 0..8 {
        let s = store.clone();
        let a = approval(&format!("ap_{conn}_{i}"), &conn, u, Some("k1"));
        set.spawn(async move { s.create_approval_capped(&a, 10).await });
    }

    let mut ids = Vec::new();

    while let Some(r) = set.join_next().await {
        match r.unwrap() {
            Ok(Queued::Created) => ids.push(None),
            Ok(Queued::Existing(a)) => ids.push(Some(a.id)),
            other => panic!("{tag}: {other:?}"),
        }
    }

    assert_eq!(ids.iter().filter(|x| x.is_none()).count(), 1, "{tag}: one insert wins");
    assert_eq!(store.count_pending(&conn).await.unwrap(), 1, "{tag}");
}

#[tokio::test]
async fn the_pending_cap_and_operation_keys_hold_under_races_on_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    cap_holds_under_a_race(&store, "sqlite").await;
    one_key_one_row(&store, "sqlite").await;
}

#[tokio::test]
async fn the_pending_cap_and_operation_keys_hold_under_races_on_postgres() {
    let Ok(url) = std::env::var("FORGE_TEST_POSTGRES_URL") else { return };
    let store = Store::connect(&url).await.unwrap();
    let tag = format!("pg{}", UserId::new().to_string().replace('-', ""));
    cap_holds_under_a_race(&store, &tag).await;
    one_key_one_row(&store, &tag).await;
}

/// Connections and pending approvals from before scopes survive the
/// upgrade: the connection stays unscoped (no new reach, none taken
/// away) and the approval keeps its state with no operation key.
#[tokio::test]
async fn connections_and_approvals_survive_the_upgrade_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge.db");
    let old = Store::open_sqlite_until(&path, BEFORE_SCOPES).await.unwrap();
    let u = user(&old).await;

    sqlx::query(
        "INSERT INTO agent_connections (id, user_id, client_id, client_name, redirect_host, resource, mode, created_at)
         VALUES ('ac_old', $1, 'mcp_old', 'Old agent', '127.0.0.1', 'https://forge.example/mcp', 'auto', 1)",
    )
    .bind(u.to_string())
    .execute(old.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO approvals (id, kind, user_id, connection_id, requester, action, request, summary, mfa_required,
                                status, created_at, expires_at)
         VALUES ('ap_old', 'mcp.tool', $1, 'ac_old', 'Old agent', 'forge_refresh_stack', '{}', 'refresh', 0,
                 'pending', 1, 9999999999999)",
    )
    .bind(u.to_string())
    .execute(old.pool())
    .await
    .unwrap();
    drop(old);

    let store = Store::open_sqlite(&path).await.unwrap();
    let c = store.get_connection("ac_old").await.unwrap().unwrap();
    assert_eq!(c.scope, None, "unscoped, as before");
    assert_eq!(c.mode, AgentMode::Auto);
    assert!(c.revoked_at.is_none());

    let a = store.get_approval("ap_old").await.unwrap().unwrap();
    assert_eq!(a.status, ApprovalStatus::Pending);
    assert_eq!(a.operation_key, None);
    assert_eq!(store.count_pending("ac_old").await.unwrap(), 1);
}
