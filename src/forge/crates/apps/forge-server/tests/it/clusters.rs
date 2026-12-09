//! Cluster create, update and delete: the answers for each refusal, status
//! and body, pinned before the logic moved into `forge_nodes::clusters`.

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start};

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
async fn cluster_input_refusals_answer_as_before() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let bad = |detail: &str| problem(StatusCode::BAD_REQUEST, "bad_request", detail);
    let name = "cluster name: 1-63 letters, digits, space, - _ .";
    let image = "image must be a PNG, JPEG, WebP, GIF or SVG data URL";
    let big = format!("data:image/png;base64,{}", "A".repeat(128 * 1024));
    let cases = [
        (json!({ "name": "" }), bad(name)),
        (json!({ "name": "a/b" }), bad(name)),
        (json!({ "name": "x".repeat(64) }), bad(name)),
        (json!({ "name": "ok", "abbr": "ABCDE" }), bad("abbreviation: up to 4 letters or digits")),
        (json!({ "name": "ok", "abbr": "A-B" }), bad("abbreviation: up to 4 letters or digits")),
        (json!({ "name": "ok", "icon": "data:text/html;base64,AAAA" }), bad(image)),
        (json!({ "name": "ok", "icon": "data:image/png;base64,<>" }), bad(image)),
        (json!({ "name": "ok", "icon": big }), bad("image is larger than 128 KB")),
    ];

    for (body, want) in &cases {
        let (s, e) = admin.post("/api/v1/clusters", body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
        assert_eq!(&e, want);
    }

    // The same checks apply on update, and the mode is fixed.
    let (s, c) = admin.post("/api/v1/clusters", json!({ "name": " lab ", "abbr": "lb", "icon": "" })).await;
    assert_eq!(s, StatusCode::CREATED, "{c}");
    assert_eq!((c["name"].as_str(), c["abbr"].as_str()), (Some("lab"), Some("LB")));
    let path = format!("/api/v1/clusters/{}", c["id"].as_str().unwrap());

    for (body, want) in &cases {
        let (s, e) = admin.put(&path, body.clone()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
        assert_eq!(&e, want);
    }

    let (s, e) = admin.put(&path, json!({ "name": "lab", "mode": "swarm" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("a cluster's mode cannot be changed after it is created"));

    // An unknown environment is a 404; an icon absent on update is kept.
    let unknown = forge_core::EnvironmentId::new();
    let (s, e) = admin.put(&path, json!({ "name": "lab", "environment_id": unknown })).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    let (s, u) = admin.put(&path, json!({ "name": "lab-2", "description": "d" })).await;
    assert_eq!(s, StatusCode::OK, "{u}");
    assert_eq!(
        (u["name"].as_str(), u["abbr"].as_str(), u["description"].as_str()),
        (Some("lab-2"), Some("LB"), Some("d"))
    );
}

#[tokio::test]
async fn a_cluster_with_environments_cannot_be_deleted() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, c) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (s, p) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    assert_eq!(s, StatusCode::CREATED, "{p}");
    let (s, env) = admin
        .post("/api/v1/environments", json!({ "name": "web", "cluster_id": c["id"], "project_id": p["id"] }))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{env}");
    let path = format!("/api/v1/clusters/{}", c["id"].as_str().unwrap());

    let (s, e) = admin.call(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert_eq!(
        e,
        problem(StatusCode::CONFLICT, "conflict", "move this cluster's environments to another cluster first: web")
    );

    let (_, empty) = admin.post("/api/v1/clusters", json!({ "name": "empty" })).await;
    let path = format!("/api/v1/clusters/{}", empty["id"].as_str().unwrap());
    let (s, _) = admin.call(reqwest::Method::DELETE, &path, None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = admin.get(&path).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_node_with_cluster_roles_cannot_move() {
    use forge_core::model::{AgentStatus, ClusterProfileRecord, NodeRole};
    use forge_core::swarm::{MemberRole, MemberState, SwarmMember, SwarmRepository};
    use reqwest::Method;

    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let n = crate::api_authz::nodes::test_node(&h, "db-1", NodeRole::Worker, AgentStatus::Offline);
    forge_core::ports::ServerRepository::create_server(&h.app.state.store, &n).await.unwrap();
    let (_, a) = admin.post("/api/v1/clusters", json!({ "name": "a" })).await;
    let (_, b) = admin.post("/api/v1/clusters", json!({ "name": "b" })).await;
    let path = format!("/api/v1/servers/{}", n.id);

    // An unknown cluster is a 404.
    let (s, e) = admin.call(Method::PATCH, &path, Some(json!({ "cluster_id": forge_core::ClusterId::new() }))).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");

    let (s, e) = admin.call(Method::PATCH, &path, Some(json!({ "cluster_id": a["id"] }))).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    let a_id: forge_core::ClusterId = a["id"].as_str().unwrap().parse().unwrap();
    let store = &h.app.state.store;
    let member = SwarmMember {
        server_id: n.id,
        cluster_id: a_id,
        node_id: "x".into(),
        role: MemberRole::Worker,
        advertise_addr: String::new(),
        manager_addr: String::new(),
        state: MemberState::Joined,
        error: String::new(),
        updated_at: forge_core::Timestamp(0),
    };
    store.put_member(&member).await.unwrap();
    let profile = ClusterProfileRecord {
        cluster_id: a_id,
        profile: json!({ "ingress": { "edges": [{ "server_id": n.id.to_string() }] } }),
        status: json!({}),
        updated_at: forge_core::Timestamp(0),
    };
    forge_core::ports::ClusterProfileRepository::put_cluster_profile(store, &profile).await.unwrap();

    let (s, e) = admin.call(Method::PATCH, &path, Some(json!({ "cluster_id": b["id"] }))).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let detail = "the node is still the cluster's Docker Swarm member (Cluster → Swarm → Leave) and ingress edge (Cluster → Ingress); move that role to another node first";
    assert_eq!(e, problem(StatusCode::CONFLICT, "conflict", detail));
}
