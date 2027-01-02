//! Agent connection persistence.

use forge_core::model::*;
use forge_core::ports::*;
use forge_core::*;
use forge_store::Store;

#[tokio::test]
async fn unknown_connection_mode_reads_as_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let user = User {
        id: UserId::new(),
        username: Some("ada".into()),
        email: None,
        display_name: "ada".into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    };
    s.create_user(&user).await.unwrap();
    let c = AgentConnection {
        id: "ac_test".into(),
        user_id: user.id,
        client_id: "mcp_test".into(),
        client_name: "test".into(),
        redirect_host: "localhost".into(),
        resource: "https://forge.example/mcp".into(),
        mode: AgentMode::Auto,
        created_at: Timestamp(1),
        last_used_at: None,
        revoked_at: None,
        scope: None,
    };
    s.create_connection(&c).await.unwrap();
    assert_eq!(s.get_connection("ac_test").await.unwrap().map(|c| c.mode), Some(AgentMode::Auto));

    // An unknown stored mode fails safe: the connection reads as read-only
    sqlx::query("UPDATE agent_connections SET mode = 'bogus' WHERE id = $1")
        .bind("ac_test")
        .execute(s.pool())
        .await
        .unwrap();
    assert_eq!(s.get_connection("ac_test").await.unwrap().map(|c| c.mode), Some(AgentMode::ReadOnly));
    assert_eq!(s.list_connections(Some(user.id)).await.unwrap()[0].mode, AgentMode::ReadOnly);
}

/// Anonymous registrations do not use up the hourly room of connectors that
/// name themselves by a metadata document, nor the other way round.
#[tokio::test]
async fn registered_and_metadata_clients_are_counted_apart() {
    use forge_core::model::OAuthClientRecord;
    use forge_core::ports::ConnectorRepository;

    let dir = tempfile::tempdir().unwrap();
    let store = forge_store::Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    let client = |id: &str| OAuthClientRecord {
        client_id: id.into(),
        name: "agent".into(),
        redirect_uris: vec!["https://agent.example/cb".into()],
        created_at: forge_core::Timestamp(10),
        created_ip: None,
        revoked_at: None,
        last_used_at: None,
    };

    store.create_client(&client("mcp_a")).await.unwrap();
    store.create_client(&client("mcp_b")).await.unwrap();
    store.save_metadata_client(&client("https://agent.example/client.json")).await.unwrap();

    assert_eq!(store.count_clients_since(forge_core::Timestamp(10), false).await.unwrap(), 2);
    assert_eq!(store.count_clients_since(forge_core::Timestamp(10), true).await.unwrap(), 1);
    assert_eq!(store.count_clients_since(forge_core::Timestamp(11), true).await.unwrap(), 0);
}
