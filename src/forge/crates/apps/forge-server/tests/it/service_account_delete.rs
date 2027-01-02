//! Deleting a service account removes its tokens, sessions and access, keeps
//! its audit history, frees its owner and its name, and is refused while a
//! deploy webhook runs as it.

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, Harness, PASSWORD, start, step_up};

async fn admin_mfa(h: &Harness) -> Client {
    let mut c = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut c).await;

    c
}

async fn account(admin: &Client, body: Value) -> (String, String) {
    let (s, sa) = admin.post("/api/v1/service-accounts", body).await;
    assert_eq!(s, StatusCode::CREATED, "{sa}");
    let id = sa["id"].as_str().unwrap().to_owned();
    let url = format!("/api/v1/service-accounts/{id}");

    (id, url)
}

async fn delete(c: &Client, url: &str) -> (StatusCode, Value) {
    c.call(Method::DELETE, url, None).await
}

#[tokio::test]
async fn a_deleted_account_loses_its_access_and_keeps_its_audit_history() {
    let h = start().await;
    let admin = admin_mfa(&h).await;
    let ws = &h.default_org;
    let owner = json!({ "username": "owner", "email": "owner@example.com", "password": PASSWORD, "display_name": "O" });
    let (s, owner) = admin.post("/api/v1/users", owner).await;
    assert!(s.is_success(), "{owner}");
    let owner_url = format!("/api/v1/users/{}", owner["id"].as_str().unwrap());
    let (id, url) = account(&admin, json!({ "name": "old-ci", "owner": "owner@example.com" })).await;

    // Access by an assignment of its own and through a group.
    let (_, p) =
        admin.post("/api/v1/access/profiles", json!({ "name": "CI", "actions": ["view", "workspace.manage"] })).await;
    let scope = format!("workspace:{ws}");
    let (s, a) =
        admin.post("/api/v1/access/assignments", json!({ "user_id": id, "profile_id": p["id"], "scope": scope })).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");
    let (s, g) = admin.post("/api/v1/access/groups", json!({ "name": "robots" })).await;
    assert_eq!(s, StatusCode::CREATED, "{g}");
    let member = format!("/api/v1/access/groups/{}/members/{id}", g["id"].as_str().unwrap());
    let (s, m) = admin.put(&member, json!({})).await;
    assert!(s.is_success(), "{m}");

    let (_, t) = admin.post(&format!("{url}/tokens"), json!({ "name": "gha" })).await;
    let mut ci = Client::anonymous(&h.base);
    ci.bearer = t["secret"].as_str().map(str::to_owned);
    assert_eq!(ci.post("/api/v1/clusters", json!({ "name": "x" })).await.0, StatusCode::CREATED);

    // Its owner cannot go first, nobody without the permission may delete it,
    // and a person is not a service account.
    let (s, out) = delete(&admin, &owner_url).await;
    assert_eq!(s, StatusCode::CONFLICT, "{out}");
    assert!(out.to_string().contains("service accounts"), "{out}");
    assert_eq!(delete(&ci, &url).await.0, StatusCode::FORBIDDEN);
    let person = format!("/api/v1/service-accounts/{}", owner["id"].as_str().unwrap());
    assert_eq!(delete(&admin, &person).await.0, StatusCode::NOT_FOUND);

    let (s, out) = delete(&admin, &url).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{out}");

    // Nothing of it is left, in the lists or for its token.
    assert_eq!(ci.get("/api/v1/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(delete(&admin, &url).await.0, StatusCode::NOT_FOUND);

    for path in ["/api/v1/service-accounts", "/api/v1/users", "/api/v1/access/assignments", "/api/v1/access/groups"] {
        let (s, list) = admin.get(path).await;
        assert_eq!(s, StatusCode::OK, "{path}");
        assert!(!list.to_string().contains(&id), "{path}: {list}");
    }

    // Its own entries and the ones about it stay, and the delete says what went.
    let (_, audit) = admin.get("/api/v1/audit?limit=300").await;
    let entries = audit.as_array().unwrap();
    assert!(entries.iter().any(|e| e["actor"].as_str().is_some_and(|a| a.contains(&id))), "{audit}");
    assert!(entries.iter().any(|e| e["action"] == "service_account.create"), "{audit}");
    let gone = entries.iter().find(|e| e["action"] == "service_account.delete" && e["outcome"] == "success");
    let details = &gone.unwrap_or_else(|| panic!("no delete in {audit}"))["details"];
    assert_eq!(details["name"], "svc-old-ci", "{details}");
    assert_eq!((&details["tokens_revoked"], &details["assignments_removed"]), (&json!(1), &json!(1)), "{details}");

    // The name is free again, and a new account starts with no access.
    let (again, again_url) = account(&admin, json!({ "name": "old-ci" })).await;
    assert_ne!(again, id);
    assert_eq!(delete(&admin, &again_url).await.0, StatusCode::NO_CONTENT);

    // The owner can go now.
    let (s, out) = delete(&admin, &owner_url).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{out}");
}

#[tokio::test]
async fn an_account_a_webhook_runs_as_is_not_deleted() {
    let h = start().await;
    let admin = admin_mfa(&h).await;
    let (_, cl) = admin.post("/api/v1/clusters", json!({ "name": "dev" })).await;
    let (_, shop) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let (_, env) = admin
        .post("/api/v1/environments", json!({ "name": "prod", "cluster_id": cl["id"], "project_id": shop["id"] }))
        .await;
    let web = json!({ "environment_id": env["id"], "name": "web", "runtime": "container", "image": "nginx:1.27" });
    let (_, web) = admin.post("/api/v1/services", web).await;
    let target = json!({ "kind": "service", "id": web["id"] });
    let hook = json!({ "name": "release", "target": target, "create_service_account": true });
    let (s, minted) = admin.post("/api/v1/webhooks", hook).await;
    assert_eq!(s, StatusCode::CREATED, "{minted}");
    let url = format!("/api/v1/service-accounts/{}", minted["webhook"]["run_as"].as_str().unwrap());

    let (s, out) = delete(&admin, &url).await;
    assert_eq!(s, StatusCode::CONFLICT, "{out}");
    assert!(out.to_string().contains("release"), "the webhook is named: {out}");
    let (_, audit) = admin.get("/api/v1/audit?limit=50").await;
    let refused =
        audit.as_array().unwrap().iter().any(|e| e["action"] == "service_account.delete" && e["outcome"] == "denied");
    assert!(refused, "{audit}");

    let hook_url = format!("/api/v1/webhooks/{}", minted["webhook"]["id"].as_str().unwrap());
    assert!(delete(&admin, &hook_url).await.0.is_success());
    assert_eq!(delete(&admin, &url).await.0, StatusCode::NO_CONTENT);
}
