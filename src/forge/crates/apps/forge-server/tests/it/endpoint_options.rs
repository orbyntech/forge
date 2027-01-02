//! What the control plane does with an endpoint's options before a node sees
//! them (D-355), and its Let's Encrypt certificates in alert rules.

use std::time::Duration;

use forge_core::ports::SiteRepository;
use forge_core::tags::FactsRepository;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start};
use crate::edge_security::step_up;
use crate::endpoints::{add_node, on_node};

fn logged(site: &Value) -> &Value {
    &site["config"]["spec"]["access_log_query"]
}

#[tokio::test]
async fn a_new_endpoint_masks_secrets_in_its_log() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let edge = add_node(&h, "edge-1").await;
    let body = |extra: Value| on_node("shop", &edge, extra);

    let (s, p) = admin.post("/api/v1/sites/preview", body(json!({}))).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert!(p["config"].as_str().unwrap().contains("access_token"), "the preview shows the mask: {p}");

    let (s, site) = admin.post("/api/v1/sites", body(json!({}))).await;
    assert_eq!((s, logged(&site)), (StatusCode::CREATED, &json!("masked")), "{site}");
    let path = format!("/api/v1/sites/{}", site["id"].as_str().unwrap());

    // Only a request that says so changes it; silence keeps what is stored.
    // `full` is the default of the node command, so it is stored as nothing.
    let (s, site) = admin.put(&path, body(json!({ "access_log_query": "full" }))).await;
    assert_eq!((s, logged(&site)), (StatusCode::OK, &Value::Null), "{site}");
    let (_, site) = admin.put(&path, body(json!({}))).await;
    assert_eq!(logged(&site), &Value::Null, "an existing endpoint is not changed unasked");
    admin.put(&path, body(json!({ "access_log_query": "off" }))).await;
    let (_, site) = admin.put(&path, body(json!({}))).await;
    assert_eq!(logged(&site), "off");
    h.app.stop().await;
}

/// The cluster says how a new endpoint starts; after that only the endpoint
/// decides (D-357).
#[tokio::test]
async fn the_endpoint_decides_about_hsts() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let edge = add_node(&h, "edge-1").await;
    let (_, c) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let cid = c["id"].as_str().unwrap().to_owned();
    let node = format!("/api/v1/servers/{}", edge.id);
    admin.call(Method::PATCH, &node, Some(json!({ "cluster_id": cid }))).await;
    let cluster = json!({ "kind": "cluster", "cluster_id": cid });
    let profile = async |hsts: bool| {
        let nginx = json!({ "hsts": hsts });
        let p = json!({ "ingress": { "mode": "standalone", "edges": [{ "server_id": edge.id }], "nginx": nginx } });
        let (s, b) = admin.put(&format!("/api/v1/clusters/{cid}/profile"), p).await;
        assert_eq!(s, StatusCode::OK, "{b}");
    };
    let body = |name: &str, extra: Value| {
        let mut v = on_node(name, &edge, extra);
        v["placement"] = cluster.clone();
        v
    };

    // On is the default of the node command, so it is stored as nothing.
    let hsts = |site: &Value| site["config"]["spec"].get("hsts").cloned().unwrap_or(json!(true));

    profile(false).await;
    let (s, site) = admin.post("/api/v1/sites", body("shop", json!({}))).await;
    assert_eq!((s, hsts(&site)), (StatusCode::CREATED, json!(false)), "it starts as the cluster says: {site}");
    let path = format!("/api/v1/sites/{}", site["id"].as_str().unwrap());

    profile(true).await;
    let (_, site) = admin.put(&path, body("shop", json!({}))).await;
    assert_eq!(hsts(&site), json!(false), "the cluster does not change an existing endpoint");
    let (_, site) = admin.put(&path, body("shop", json!({ "hsts": true }))).await;
    assert_eq!(hsts(&site), json!(true));

    let (_, site) = admin.post("/api/v1/sites", body("api", json!({ "hsts": false }))).await;
    assert_eq!(hsts(&site), json!(false), "one that says so stays without: {site}");
    let (_, site) = admin.post("/api/v1/sites", body("web", json!({}))).await;
    assert_eq!(hsts(&site), json!(true));
    let (_, site) = admin.post("/api/v1/sites", on_node("alone", &edge, json!({}))).await;
    assert_eq!(hsts(&site), json!(true), "on without a cluster");
    h.app.stop().await;
}

#[tokio::test]
async fn an_allow_that_can_never_match_is_refused() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let edge = add_node(&h, "edge-1").await;
    let body = |access: Value| on_node("shop", &edge, json!({ "custom": "allow 192.0.2.7;", "access": access }));

    let listed = body(json!({ "allow": ["192.0.2.0/29"] }));
    let (s, p) = admin.post("/api/v1/sites/preview", listed.clone()).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!((&p["custom_error"]["line"], &p["custom_error"]["directive"]), (&json!(1), &json!("allow")), "{p}");
    let (s, e) = admin.post("/api/v1/sites", listed).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");

    let (s, b) = admin.post("/api/v1/sites", body(json!({}))).await;
    assert_eq!(s, StatusCode::CREATED, "without a list the custom rule works: {b}");
    h.app.stop().await;
}

#[tokio::test]
async fn one_endpoint_answers_unknown_names() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (edge, other) = (add_node(&h, "edge-1").await, add_node(&h, "edge-2").await);
    let default = json!({ "default_site": true });

    let (s, first) = admin.post("/api/v1/sites", on_node("shop", &edge, default.clone())).await;
    assert_eq!(s, StatusCode::CREATED, "{first}");
    let (s, e) = admin.post("/api/v1/sites", on_node("docs", &edge, default.clone())).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let (s, b) = admin.post("/api/v1/sites", on_node("docs", &other, default.clone())).await;
    assert_eq!(s, StatusCode::CREATED, "another node has its own: {b}");
    let path = format!("/api/v1/sites/{}", first["id"].as_str().unwrap());
    let (s, b) = admin.put(&path, on_node("shop", &edge, default)).await;
    assert_eq!(s, StatusCode::OK, "it does not conflict with itself: {b}");
    h.app.stop().await;
}

#[tokio::test]
async fn an_older_agent_is_named_before_anything_is_sent() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let edge = add_node(&h, "edge-1").await;
    let (_, site) = admin.post("/api/v1/sites", on_node("shop", &edge, json!({ "maintenance": true }))).await;
    let apply = format!("/api/v1/sites/{}/apply", site["id"].as_str().unwrap());

    let (s, e) = admin.post(&apply, json!({})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert!(e.to_string().contains("update the agent on edge-1 first"), "{e}");

    // With an agent that reads the options the command goes out (and fails:
    // no agent is connected here).
    let now = h.app.state.clock.now();
    h.app.state.store.put_facts(edge.id, &json!({ "site_options": true }), now).await.unwrap();
    let (s, r) = admin.post(&apply, json!({})).await;
    assert!(s == StatusCode::OK || !r.to_string().contains("update the agent"), "{r}");
    h.app.stop().await;
}

#[tokio::test]
async fn a_rule_watches_the_certificates_of_lets_encrypt() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let edge = add_node(&h, "edge-1").await;
    let store = &h.app.state.store;
    let (_, saved) = admin
        .post("/api/v1/sites", on_node("shop", &edge, json!({ "tls": "acme", "acme_email": "ops@example.com" })))
        .await;
    let id = saved["id"].as_str().unwrap();
    let now = h.app.state.clock.now();
    let mut site = store.get_site(id).await.unwrap().unwrap();
    site.edge_status[edge.id.to_string()] = json!({ "status": "applied", "cert": {
        "checked_at": now, "days_left": 60, "domains": ["shop.example.com"], "uncovered": ["www.example.com"],
    } });
    store.put_site(&site).await.unwrap();

    let (_, all) = admin.get("/api/v1/alert-rule-templates").await;
    let template = all.as_array().unwrap().iter().find(|t| t["id"] == "certificate-problem").unwrap().clone();
    let certificate = format!("{id}@{}", edge.id);
    let rule = |ids: Value| {
        json!({ "name": "Certificates", "severity": template["severity"], "subject": template["subject"],
                "scope": { "kind": "certificates", "ids": ids },
                "spec": { "trigger": template["spec"]["trigger"], "mode": { "mode": "immediate" }, "recovery": template["spec"]["recovery"] } })
    };
    let (s, e) = admin.post("/api/v1/alert-rules", rule(json!([format!("other@{}", edge.id)]))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    let (s, r) = admin.post("/api/v1/alert-rules", rule(json!([certificate]))).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");

    let end = std::time::Instant::now() + Duration::from_secs(90);

    let alarm = loop {
        let (_, active) = admin.get("/api/v1/alarms?active=true").await;

        if let Some(a) = active.as_array().and_then(|a| a.first()) {
            break a.clone();
        }

        assert!(std::time::Instant::now() < end, "no alarm");
        tokio::time::sleep(Duration::from_millis(500)).await;
    };

    assert_eq!(alarm["resource"], json!({ "kind": "certificate", "id": certificate }), "{alarm}");
    assert_eq!(alarm["server"], edge.id.to_string());
    assert_eq!(alarm["fired_value"], json!({ "type": "state", "value": "incomplete" }));
    h.app.stop().await;
}
