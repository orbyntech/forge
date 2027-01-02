//! Saved analytics queries (migration 0023).

use forge_core::analytics_sql::*;
use forge_core::*;
use forge_store::Store;

fn query(name: &str, sql: &str) -> AnalyticsQuery {
    AnalyticsQuery {
        id: AnalyticsQueryId::new(),
        name: name.into(),
        sql: sql.into(),
        created_at: Timestamp(10),
        updated_at: Timestamp(10),
    }
}

#[tokio::test]
async fn queries_are_named_once_changed_and_capped() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();

    let b = query("b", "SELECT 2");
    assert_eq!(s.create_query(&b, 2).await.unwrap(), QueryCreated::Created);
    assert_eq!(s.create_query(&query("b", "SELECT 3"), 2).await.unwrap(), QueryCreated::NameTaken);
    let a = query("a", "SELECT 1");
    assert_eq!(s.create_query(&a, 2).await.unwrap(), QueryCreated::Created);
    assert_eq!(s.create_query(&query("c", "SELECT 3"), 2).await.unwrap(), QueryCreated::Full);
    assert_eq!(s.list_queries().await.unwrap(), [a.clone(), b.clone()], "by name");

    let renamed = AnalyticsQuery { name: "z".into(), sql: "SELECT 9".into(), updated_at: Timestamp(20), ..a.clone() };
    assert!(s.update_query(&renamed).await.unwrap());
    assert_eq!(s.get_query(a.id).await.unwrap(), Some(renamed.clone()));
    let taken = AnalyticsQuery { name: "b".into(), ..renamed };
    assert!(matches!(s.update_query(&taken).await, Err(DomainError::Conflict(_))));
    assert!(!s.update_query(&query("new", "SELECT 1")).await.unwrap());

    assert!(s.delete_query(a.id).await.unwrap());
    assert!(!s.delete_query(a.id).await.unwrap());
}
