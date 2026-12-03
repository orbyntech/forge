//! The vault and uploaded certificates.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

use super::*;

#[tokio::test]
async fn vault_is_platform_admin_only_and_reveal_needs_step_up() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = &h.default_org;
    let (_, c) = admin.post("/api/v1/clusters", json!({"name": "lab"})).await;
    let cid = c["id"].as_str().unwrap().to_owned();

    let item = json!({"name": "db root", "username": "root", "password": "s3cr3t-P@ss", "url": "ssh://db1",
                      "tags": ["Prod", "db"], "links": [{"kind": "cluster", "id": cid}]});

    // Writing to the vault goes through Cedar (`secret.manage`): MFA (#13 inventory).
    let other_admin = user_with_role(&h, &admin, "pa2@example.com", "platform_admin", "platform:root").await;
    let (s, e) = other_admin.post("/api/v1/vault/items", item.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    step_up(&mut admin).await;
    let (s, created) = admin.post("/api/v1/vault/items", item).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["tags"], json!(["prod", "db"]));
    assert_eq!(created["links"][0]["name"], "lab");
    assert!(created.get("password").is_none() && created.get("sealed").is_none());
    let (_, list) = admin.get("/api/v1/vault/items").await;
    assert!(!list.to_string().contains("s3cr3t-P@ss"), "list never carries the password");

    // Bad input.
    let bad = json!({"name": "x", "password": "p", "url": "javascript:alert(1)"});
    assert_eq!(admin.post("/api/v1/vault/items", bad).await.0, StatusCode::BAD_REQUEST);
    let bad = json!({"name": "x", "password": "p", "links": [{"kind": "node", "id": "nope"}]});
    assert_eq!(admin.post("/api/v1/vault/items", bad).await.0, StatusCode::BAD_REQUEST);

    // A workspace admin is not a platform admin: no access at all.
    let wsa = user_with_role(&h, &admin, "wsa@example.com", "workspace_admin", &format!("workspace:{ws}")).await;
    assert_eq!(wsa.get("/api/v1/vault/items").await.0, StatusCode::FORBIDDEN);
    assert_eq!(wsa.post(&format!("/api/v1/vault/items/{id}/reveal"), json!({})).await.0, StatusCode::FORBIDDEN);

    // A platform admin without step-up MFA cannot reveal, nor change or delete.
    let reveal = format!("/api/v1/vault/items/{id}/reveal");
    let (s, e) = other_admin.post(&reveal, json!({})).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(e["title"], "step_up_required", "{e}");
    let item_url = format!("/api/v1/vault/items/{id}");
    assert_eq!(other_admin.call(Method::DELETE, &item_url, None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(other_admin.get("/api/v1/vault/items").await.0, StatusCode::OK, "listing needs no MFA");

    let (s, r) = admin.post(&reveal, json!({})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(r["password"], "s3cr3t-P@ss");

    // Rotate, then reveal the new one; editing without a password keeps it.
    let upd = json!({"name": "db root", "username": "root", "password": "n3w-P@ss!", "tags": ["db"]});
    assert_eq!(admin.call(Method::PUT, &format!("/api/v1/vault/items/{id}"), Some(upd)).await.0, StatusCode::OK);
    let keep = json!({"name": "db root (renamed)", "username": "root", "tags": ["db"]});
    assert_eq!(admin.call(Method::PUT, &format!("/api/v1/vault/items/{id}"), Some(keep)).await.0, StatusCode::OK);
    assert_eq!(admin.post(&reveal, json!({})).await.1["password"], "n3w-P@ss!");

    // Every reveal is audited, the value never is.
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    let text = audit.to_string();
    assert!(text.contains("vault.reveal"));

    // Secrets with `-`, `@` and `!` cannot occur by chance in the base64
    // signatures and hex hashes the audit JSON carries.
    assert!(!text.contains("n3w-P@ss") && !text.contains("s3cr3t-P@ss"), "no secret in the audit log");

    assert_eq!(admin.call(Method::DELETE, &format!("/api/v1/vault/items/{id}"), None).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn uploaded_certificates_are_validated_sealed_and_never_returned() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let ws = &h.default_org;
    let pair = rcgen::generate_simple_self_signed(vec!["shop.example.com".to_owned()]).unwrap();
    let (crt, key) = (pair.cert.pem(), pair.signing_key.serialize_pem());
    let other = rcgen::generate_simple_self_signed(vec!["x.example.com".to_owned()]).unwrap();

    // Key from another certificate: refused.
    let (s, body) = admin
        .post(
            "/api/v1/certificates",
            json!({"name": "bad", "chain_pem": crt, "key_pem": other.signing_key.serialize_pem()}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{body}");

    let viewer = user_with_role(&h, &admin, "v@example.com", "customer", &format!("workspace:{ws}")).await;
    let upload = json!({"name": "shop", "chain_pem": crt, "key_pem": key});
    assert_eq!(viewer.post("/api/v1/certificates", upload.clone()).await.0, StatusCode::FORBIDDEN);
    let (s, cert) = admin.post("/api/v1/certificates", upload).await;
    assert_eq!(s, StatusCode::CREATED, "{cert}");
    assert_eq!(cert["domains"], json!(["shop.example.com"]));
    assert!(cert["days_left"].as_i64().unwrap() > 0);
    let id = cert["id"].as_str().unwrap().to_owned();

    let (_, list) = admin.get("/api/v1/certificates").await;
    assert!(!list.to_string().contains("PRIVATE KEY"), "the key never leaves the server");

    // Endpoints must be covered by the certificate.
    let site = |domain: &str| json!({"name": "shop", "domains": [domain], "upstreams": ["10.0.0.5:80"], "edges": [], "tls": "uploaded", "cert_id": id});
    let (s, body) = admin.post("/api/v1/sites", site("other.example.com")).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{body}");
    let mut node = test_node(&h, "edge", forge_core::model::NodeRole::Worker, forge_core::model::AgentStatus::Online);
    node.cluster_id = None;
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &node).await.unwrap();
    let mut ok = site("shop.example.com");
    ok["edges"] = json!([node.id]);
    let (s, created) = admin.post("/api/v1/sites", ok).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    assert!(!created.to_string().contains("PRIVATE KEY"));

    // In use: cannot be deleted.
    let url = format!("/api/v1/certificates/{id}");
    assert_eq!(admin.call(Method::DELETE, &url, None).await.0, StatusCode::CONFLICT);
    let (_, audit) = admin.get("/api/v1/audit?limit=50").await;
    assert!(audit.to_string().contains("certificate.upload"));
    assert!(!audit.to_string().contains("PRIVATE KEY"));
}
