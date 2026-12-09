//! The cluster fabric's answers, status and body, pinned before its logic
//! moved into `forge_nodes::fabric`.

use forge_core::model::{AgentStatus, NodeRole};
use forge_core::ports::{FabricRepository, ServerRepository};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::api_authz::test_node;
use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start, step_up};

/// The problem body the API answers a refusal with.
fn problem(status: StatusCode, code: &str, detail: &str) -> Value {
    json!({
        "type": format!("https://docs.orbyn.dev/errors/{code}"),
        "title": code,
        "status": status.as_u16(),
        "detail": detail,
    })
}

#[tokio::test]
async fn fabric_answers_are_pinned() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let store = &h.app.state.store;
    let (_, c) = admin.post("/api/v1/clusters", json!({"name": "lab"})).await;
    let cid: forge_core::ClusterId = c["id"].as_str().unwrap().parse().unwrap();
    let url = format!("/api/v1/clusters/{cid}/fabric");
    let mut a = test_node(&h, "n-a", NodeRole::Worker, AgentStatus::Offline);
    a.cluster_id = Some(cid);
    store.create_server(&a).await.unwrap();

    // Without a plan: the members and no spec; apply and resync are 404s.
    let (s, v) = admin.get(&url).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let members = json!([{ "id": a.id, "name": "n-a", "address": "n-a", "status": "offline", "os": "linux" }]);
    assert_eq!(v, json!({ "spec": null, "members": members, "services": [] }));
    let none = problem(StatusCode::NOT_FOUND, "not_found", "this cluster has no network yet");
    let (s, e) = admin.post(&format!("{url}/apply"), json!({})).await;
    assert_eq!((s, e), (StatusCode::NOT_FOUND, none.clone()));
    let (s, e) = admin.post(&format!("{url}/nodes/{}/resync", a.id), json!({})).await;
    assert_eq!((s, e), (StatusCode::NOT_FOUND, none));

    // Suggestions: the prefix range, and the full answer.
    let (s, e) = admin.post(&format!("{url}/suggest"), json!({"prefix": 15})).await;
    let range = problem(StatusCode::BAD_REQUEST, "bad_request", "prefix must be between 16 and 24");
    assert_eq!((s, e), (StatusCode::BAD_REQUEST, range.clone()));
    let (s, e) = admin.post("/api/v1/fabric/suggest", json!({"prefix": 25})).await;
    assert_eq!((s, e), (StatusCode::BAD_REQUEST, range));
    let (s, v) = admin.post(&format!("{url}/suggest"), json!({"prefix": 20})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, json!({ "subnet": "10.64.0.0/20", "pool": "10.64.0.0/10", "domain": "lab.local", "taken": [] }));

    // Refusals on save.
    let routed = json!({"spec": {"subnet": "10.64.0.0/16", "mode": "routed", "domain": "lab.forge.internal"}});
    let (s, e) = admin.call(Method::PUT, &url, Some(routed)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let routed_detail = "routed mode is not supported; use \"mesh\" (the encrypted WireGuard mesh)";
    assert_eq!(e, problem(StatusCode::BAD_REQUEST, "bad_request", routed_detail));
    let spec = json!({"subnet": "10.64.0.0/16", "mode": "mesh", "domain": "lab.forge.internal"});
    let pin = json!({"spec": spec, "pins": [{"kind": "node", "owner": a.id, "cidr": "10.64.1.5/32"}]});
    let (s, e) = admin.call(Method::PUT, &url, Some(pin)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let pin_detail = format!("10.64.1.5/32 for {} is outside the node range of 10.64.0.0/16", a.id);
    assert_eq!(e, problem(StatusCode::BAD_REQUEST, "bad_request", &pin_detail));
    assert!(admin.get(&url).await.1["spec"].is_null(), "a refused plan is not kept");

    // A saved plan answers its leases.
    let (s, v) = admin.call(Method::PUT, &url, Some(json!({"spec": spec}))).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let leases = v["leases"].clone();
    assert_eq!(v, json!({ "leases": leases, "restarts_containers": false, "redeploy_nodes": [] }));
    assert_eq!(leases.as_array().map(Vec::len), Some(2), "{leases}");

    // Another cluster's overlapping subnet is a conflict naming the holder.
    let (_, c2) = admin.post("/api/v1/clusters", json!({"name": "uat"})).await;
    let url2 = format!("/api/v1/clusters/{}/fabric", c2["id"].as_str().unwrap());
    let clash = json!({"spec": {"subnet": "10.64.5.0/24", "mode": "mesh", "domain": "uat.forge.internal"}});
    let (s, e) = admin.call(Method::PUT, &url2, Some(clash)).await;
    let detail = "10.64.5.0/24 overlaps 10.64.0.0/16 (cluster lab)";
    assert_eq!((s, e), (StatusCode::CONFLICT, problem(StatusCode::CONFLICT, "conflict", detail)));
    let (s, v) = admin.post("/api/v1/fabric/suggest", json!({"prefix": 16, "name": "uat"})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let taken = json!([{ "subnet": "10.64.0.0/16", "by": "cluster lab" }]);
    assert_eq!(v, json!({ "subnet": "10.65.0.0/16", "pool": "10.64.0.0/10", "domain": "uat.local", "taken": taken }));

    // Moving the subnet of a node whose container network is up names it.
    let mut rec = store.get_fabric(cid).await.unwrap().unwrap();
    rec.status = json!({ "nodes": { a.id.to_string(): { "state": "ok", "network": "ok", "next_at": 5 } } });
    store.put_fabric(&rec).await.unwrap();
    let moved = json!({"spec": {"subnet": "10.66.0.0/16", "mode": "mesh", "domain": "lab.forge.internal"}});
    let (s, v) = admin.call(Method::PUT, &url, Some(moved)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let leases = v["leases"].clone();
    assert_eq!(v, json!({ "leases": leases, "restarts_containers": true, "redeploy_nodes": ["n-a"] }));
    assert!(leases.to_string().contains("10.66."), "{leases}");

    // Apply: the member count; the caller is recorded and schedules reset.
    let (s, v) = admin.post(&format!("{url}/apply"), json!({})).await;
    assert_eq!((s, v), (StatusCode::OK, json!({ "nodes": 1 })));
    let rec = store.get_fabric(cid).await.unwrap().unwrap();
    assert!(!rec.status["applied_by"]["principal"].is_null(), "{}", rec.status);
    assert_eq!(rec.status["nodes"][a.id.to_string()]["next_at"], 0, "{}", rec.status);

    // Resync: accepted with no body.
    let (s, v) = admin.post(&format!("{url}/nodes/{}/resync", a.id), json!({})).await;
    assert_eq!((s, v), (StatusCode::ACCEPTED, json!("")));

    // Deleting an applied plan names the members it could not clean.
    let (s, v) = admin.call(Method::DELETE, &url, None).await;
    assert_eq!((s, v), (StatusCode::OK, json!({ "not_cleaned": ["n-a"] })));
    assert!(store.get_fabric(cid).await.unwrap().is_none());

    // An unknown cluster is a 404.
    let ghost = format!("/api/v1/clusters/{}/fabric", forge_core::ClusterId::new());
    let (s, _) = admin.call(Method::PUT, &ghost, Some(json!({"spec": spec}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
