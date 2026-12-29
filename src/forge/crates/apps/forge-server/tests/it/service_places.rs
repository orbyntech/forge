//! A service names its environment and project, also to somebody whose only
//! grants are on single services: two services with the same name can be
//! told apart, and nothing else opens.

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// `api` in the environments `staging` and `production` of project `shop`,
/// and the ids of (project, environment, service) for each.
async fn shop(admin: &Client) -> Vec<(String, String, String)> {
    let id = |v: &Value| v["id"].as_str().unwrap().to_owned();
    let (_, cluster) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, project) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let mut out = Vec::new();

    for name in ["staging", "production"] {
        let body = json!({ "name": name, "cluster_id": cluster["id"], "project_id": project["id"] });
        let (s, env) = admin.post("/api/v1/environments", body).await;
        assert_eq!(s, StatusCode::CREATED, "{env}");
        let body = json!({ "environment_id": env["id"], "name": "api", "runtime": "container", "image": "nginx:1.27" });
        let (s, service) = admin.post("/api/v1/services", body).await;
        assert_eq!(s, StatusCode::CREATED, "{service}");
        out.push((id(&project), id(&env), id(&service)));
    }

    out
}

#[tokio::test]
async fn a_grant_on_a_service_names_its_place_and_opens_nothing_else() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let shop = shop(&admin).await;
    let (project, staging, api) = &shop[0];
    let other = &shop[1].2;

    let body = json!({ "name": "Log reader", "actions": ["view", "log.read"] });
    let (_, profile) = admin.post("/api/v1/access/profiles", body).await;
    let login = "reader@example.com";
    h.app.state.identity.create_account(None, Some(login), login, PASSWORD).await.unwrap();
    let reader = Client::login(&h.base, login, PASSWORD).await;
    let grant = |id: &str| json!({ "login": login, "profile_id": profile["id"], "scope": format!("service:{id}") });
    let (s, a) = admin.post("/api/v1/access/assignments", grant(api)).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");

    // Only the service it was given, with the names of its place.
    let (s, list) = reader.get("/api/v1/services").await;
    assert_eq!(s, StatusCode::OK, "{list}");
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    let place = |v: &Value| (v["project_name"].clone(), v["environment_name"].clone());
    assert_eq!(place(&list[0]), (json!("shop"), json!("staging")));

    let (s, one) = reader.get(&format!("/api/v1/services/{api}")).await;
    assert_eq!((s, place(&one)), (StatusCode::OK, (json!("shop"), json!("staging"))), "{one}");

    // Knowing the names opens neither the places nor the other service.
    for path in [
        format!("/api/v1/services/{other}"),
        format!("/api/v1/projects/{project}"),
        format!("/api/v1/environments/{staging}/services/export"),
    ] {
        let s = reader.get(&path).await.0;
        assert!(s == StatusCode::FORBIDDEN || s == StatusCode::NOT_FOUND, "{path}: {s}");
    }

    for path in ["/api/v1/projects", "/api/v1/environments"] {
        let (s, v) = reader.get(path).await;
        assert!(s == StatusCode::FORBIDDEN || v == json!([]), "{path}: {s} {v}");
    }

    // The second grant: the same name twice, told apart by the environment.
    assert_eq!(admin.post("/api/v1/access/assignments", grant(other)).await.0, StatusCode::CREATED);
    let (_, list) = reader.get("/api/v1/services").await;
    let mut places: Vec<Value> = list.as_array().unwrap().iter().map(|v| v["environment_name"].clone()).collect();
    places.sort_by_key(ToString::to_string);
    assert_eq!(places, [json!("production"), json!("staging")]);
}
