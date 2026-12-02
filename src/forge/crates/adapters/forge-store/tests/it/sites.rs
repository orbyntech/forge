//! Site domains are unique per workspace in the database (D-203).

use forge_core::model::Site;
use forge_core::ports::SiteRepository;
use forge_core::{Timestamp, WorkspaceId};
use forge_store::Store;
use serde_json::json;

fn site(id: &str, ws: WorkspaceId, domains: &[&str]) -> Site {
    Site {
        id: id.into(),
        workspace_id: ws,
        name: id.into(),
        config: json!({ "spec": { "domains": domains } }),
        edge_status: json!({}),
        created_at: Timestamp(0),
        updated_at: Timestamp(0),
    }
}

async fn store_with(ws: WorkspaceId) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap();
    sqlx::query("INSERT INTO workspaces (id, name, slug, created_at) VALUES ($1, 'w', $1, 0)")
        .bind(ws.to_string())
        .execute(store.pool())
        .await
        .unwrap();

    (dir, store)
}

#[tokio::test]
async fn a_domain_is_claimed_by_one_site() {
    let ws = WorkspaceId::new();
    let (_dir, store) = store_with(ws).await;

    assert!(store.save_site_claiming(&site("a", ws, &["Shop.example.com."])).await.unwrap().is_ok());
    let taken = store.save_site_claiming(&site("b", ws, &["blog.example.com", "shop.example.com"])).await.unwrap();
    let taken = taken.unwrap_err();
    assert_eq!((taken.domain.as_str(), taken.site_id.as_str()), ("shop.example.com", "a"));
    assert!(store.get_site("b").await.unwrap().is_none(), "nothing of the refused save is written");

    // Freed by an update or a delete.
    assert!(store.save_site_claiming(&site("a", ws, &["new.example.com"])).await.unwrap().is_ok());
    assert!(store.save_site_claiming(&site("b", ws, &["shop.example.com"])).await.unwrap().is_ok());
    store.delete_site("b").await.unwrap();
    assert!(store.save_site_claiming(&site("c", ws, &["shop.example.com"])).await.unwrap().is_ok());
}

#[tokio::test]
async fn existing_conflicts_are_reported_not_fatal() {
    let ws = WorkspaceId::new();
    let (_dir, store) = store_with(ws).await;

    // Written without claiming, as before the table existed.
    store.put_site(&site("a", ws, &["x.example.com"])).await.unwrap();
    store.put_site(&site("b", ws, &["x.example.com"])).await.unwrap();

    let conflicts = store.claim_all_site_domains().await.unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(store.claim_all_site_domains().await.unwrap().len() == 1, "the backfill can run again");

    // The site that lost the claim can still be saved with the domain it had.
    let mut b = store.get_site("b").await.unwrap().unwrap();
    b.edge_status = json!({ "n": "ok" });
    let loser = if conflicts[0].site_id == "a" { b } else { store.get_site("a").await.unwrap().unwrap() };
    assert!(store.save_site_claiming(&loser).await.unwrap().is_ok());
}
