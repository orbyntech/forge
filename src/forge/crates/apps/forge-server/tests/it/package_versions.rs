//! The version catalog and update notices (D-323): lists come from storage,
//! installs name a listed version per node, and updates wait for a person.

use std::time::Duration;

use forge_core::model::{AgentStatus, InstallationStatus, NodeRole, PackageVersions, Server};
use forge_core::package_versions::{ImageTag, ImageTags, ListState, NodeBuilds, PackageVersionRepository};
use forge_core::ports::{InstallationRepository, ServerRepository};
use forge_core::tags::FactsRepository as _;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::api_authz::nodes::test_node;
use crate::common::{ADMIN_EMAIL, Client, Harness, PASSWORD, start, wait_job};
use crate::packages::{installation, step_up};

/// A node whose agent lists versions, with a stored list for one package.
async fn node_with(h: &Harness, name: &str, package: &str, channel: &str, builds: &[&str]) -> Server {
    let store = &h.app.state.store;
    let node = test_node(h, name, NodeRole::Worker, AgentStatus::Offline);
    store.create_server(&node).await.unwrap();
    let now = h.app.state.clock.now();
    store.put_facts(node.id, &json!({ "package_versions": true, "docker_version": "29.1.0" }), now).await.unwrap();
    let list = NodeBuilds {
        server_id: node.id,
        package: package.into(),
        channel: channel.into(),
        builds: builds.iter().map(|b| (*b).to_owned()).collect(),
        state: ListState::good(now),
        requested_by: None,
    };
    store.put_node_builds(&list).await.unwrap();

    node
}

async fn admin(h: &Harness) -> Client {
    let mut c = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut c).await;

    c
}

#[tokio::test]
async fn an_exact_version_installs_each_nodes_own_build() {
    let h = start().await;
    let admin = admin(&h).await;
    let ubuntu = node_with(&h, "lab-a", "postgresql", "17", &["17.10-1.pgdg24.04+1", "17.9-1.pgdg24.04+1"]).await;
    let rocky = node_with(&h, "lab-b", "postgresql", "17", &["17.10-1PGDG.rhel9"]).await;

    let (s, l) = admin.get("/api/v1/packages/postgresql/versions?q=17.").await;
    assert_eq!(s, StatusCode::OK, "{l}");
    let versions: Vec<&str> =
        l["versions"].as_array().unwrap().iter().map(|v| v["version"].as_str().unwrap()).collect();
    assert_eq!(versions, ["17.10", "17.9"], "{l}");
    assert_eq!(l["source"], "node_repositories");
    assert!(l["checked_at"].is_i64());
    assert_eq!(l["nodes"][0]["exact"], true);

    let install =
        |version: &str, nodes: Value| json!({"package": "postgresql", "version": version, "server_ids": nodes});
    let (s, e) = admin.post("/api/v1/packages/install", install("17.9", json!([ubuntu.id, rocky.id]))).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e["detail"].as_str().unwrap().contains("17.9 is not offered on lab-b"), "{e}");
    let store = &h.app.state.store;
    assert!(store.list_installations(None).await.unwrap().is_empty(), "everywhere or nowhere");

    for bad in ["17.9; id", "$(id)", "99.1"] {
        let (s, e) = admin.post("/api/v1/packages/install", install(bad, json!([ubuntu.id]))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    }

    let (s, r) = admin.post("/api/v1/packages/install", install("17.10", json!([ubuntu.id, rocky.id]))).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    assert_eq!((&r[0]["build"], &r[1]["build"]), (&json!("17.10-1.pgdg24.04+1"), &json!("17.10-1PGDG.rhel9")));
    assert_eq!(r[0]["installation"]["version"], "17", "the channel stays the key");
    assert_eq!(r[0]["job"]["payload"]["params"]["build"], "17.10-1.pgdg24.04+1");
}

#[tokio::test]
async fn a_container_package_pins_a_listed_tag() {
    let h = start().await;
    let admin = admin(&h).await;
    let node = node_with(&h, "lab-a", "docker", "stable", &[]).await;
    let store = &h.app.state.store;
    let tag = |n: &str| ImageTag { name: n.into(), digest: None, published_at: None };
    let tags = ImageTags {
        image: "rustfs/rustfs".into(),
        tags: ["latest", "1.1.0", "1.0.0", "1.2.0-preview.1"].map(tag).to_vec(),
        state: ListState::good(h.app.state.clock.now()),
    };
    store.put_image_tags(&tags).await.unwrap();
    let install = |version: &str| json!({"package": "rustfs", "version": version, "server_ids": [node.id]});

    let (s, e) = admin.post("/api/v1/packages/install", install("9.9.9")).await;
    assert_eq!(s, StatusCode::CONFLICT, "a version no list has: {e}");

    let (s, r) = admin.post("/api/v1/packages/install", install("latest")).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    assert_eq!(r[0]["build"], "1.1.0", "the newest release, not the moving tag");
}

#[tokio::test]
async fn an_old_agent_is_not_asked_for_an_exact_version() {
    let h = start().await;
    let admin = admin(&h).await;
    let node = node_with(&h, "lab-a", "nginx", "stable", &["1.24.0-2ubuntu7.1"]).await;
    let store = &h.app.state.store;
    store.put_facts(node.id, &json!({}), h.app.state.clock.now()).await.unwrap();
    let (_, l) = admin.get("/api/v1/packages/nginx/versions").await;
    assert_eq!(l["nodes"][0]["exact"], false, "{l}");
    let body = json!({"package": "nginx", "version": "1.24.0", "server_ids": [node.id]});
    let (s, e) = admin.post("/api/v1/packages/install", body).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e["detail"].as_str().unwrap().contains("too old"), "{e}");
}

#[tokio::test]
async fn updates_are_skipped_put_off_and_undone() {
    let h = start().await;
    let admin = admin(&h).await;
    let node = node_with(&h, "lab-a", "nginx", "distro", &[]).await;
    let store = &h.app.state.store;
    let mut inst = installation(&node, "nginx", InstallationStatus::Installed);
    inst.version = "stable".into();
    inst.versions = Some(PackageVersions {
        manager: "apt".into(),
        package: "nginx".into(),
        installed: "1.24.0-1".into(),
        candidate: "1.26.0-1".into(),
        ..PackageVersions::unknown()
    });
    store.put_installation(&inst).await.unwrap();
    let path = |p: &str| format!("/api/v1/installations/{}/{p}", inst.id);
    let quiet = async || {
        let (_, rows) = admin.get("/api/v1/package-updates").await;
        rows[0]["quiet"].as_bool().unwrap()
    };
    assert!(!quiet().await);

    let (s, e) = admin.put(&path("update-notice"), json!({"action": "skip", "build": "1.25.0-1"})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let (s, e) = admin.put(&path("update-notice"), json!({"action": "skip", "build": "1.26.0-1"})).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    assert!(quiet().await);
    let (s, _) = admin.put(&path("update-notice"), json!({"action": "show"})).await;
    assert!(s == StatusCode::OK && !quiet().await);
    let (s, _) = admin.put(&path("update-notice"), json!({"action": "remind_later", "days": 7})).await;
    assert!(s == StatusCode::OK && quiet().await);

    // Nothing to go back to before the first update.
    let (s, e) = admin.post(&path("rollback"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    let (s, job) = admin.post(&path("update"), json!({"build": "1.26.0-1"})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{job}");

    // It waits for the offline node; end it before the test writes the
    // installation as the update would have left it.
    let id = job["id"].as_str().unwrap();
    admin.post(&format!("/api/v1/jobs/{id}/cancel"), json!({})).await;
    wait_job(&admin, id, Duration::from_secs(30)).await;
    inst.versions.as_mut().unwrap().installed = "1.26.0-1".into();
    store.put_installation(&inst).await.unwrap();
    let (s, job) = admin.post(&path("rollback"), json!({})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{job}");
    assert_eq!(
        (&job["payload"]["action"], &job["payload"]["params"]["build"]),
        (&json!("rollback"), &json!("1.24.0-1"))
    );
}

#[tokio::test]
async fn a_database_never_changes_its_major_version_in_one_step() {
    let h = start().await;
    let admin = admin(&h).await;
    let node = node_with(&h, "lab-a", "redis", "distro", &[]).await;
    let store = &h.app.state.store;
    let mut inst = installation(&node, "redis", InstallationStatus::Installed);
    inst.versions = Some(PackageVersions {
        manager: "apt".into(),
        package: "redis-server".into(),
        installed: "5:7.0.15-1".into(),
        candidate: "5:8.0.1-1".into(),
        ..PackageVersions::unknown()
    });
    store.put_installation(&inst).await.unwrap();
    let path = |p: &str| format!("/api/v1/installations/{}/{p}", inst.id);

    let (s, e) = admin.post(&path("update"), json!({"build": "5:8.0.1-1"})).await;
    assert_eq!(s, StatusCode::CONFLICT, "{e}");
    assert!(e["detail"].as_str().unwrap().contains("back up"), "{e}");
    let (s, e) = admin.post(&path("update"), json!({"build": "5:8.0.1-1", "accept_major": true})).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{e}");
    let (s, e) = admin.post(&path("rollback"), json!({})).await;
    assert_eq!(s, StatusCode::CONFLICT, "data is never put under an older version: {e}");
}

#[tokio::test]
async fn an_images_versions_are_listed_for_its_own_flavour() {
    let h = start().await;
    let admin = admin(&h).await;
    let (_, cluster) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "web"})).await;
    let new = json!({"name": "shop-uat", "cluster_id": cluster["id"], "project_id": project["id"]});
    let (s, env) = admin.post("/api/v1/environments", new).await;
    assert!(s.is_success(), "{env}");
    let tag = |n: &str| ImageTag { name: n.into(), digest: None, published_at: None };
    let tags = ImageTags {
        image: "postgres".into(),
        tags: ["latest", "17", "17.7", "17.10", "17.10-alpine", "18.1-alpine", "18rc1"].map(tag).to_vec(),
        state: ListState::good(h.app.state.clock.now()),
    };
    h.app.state.store.put_image_tags(&tags).await.unwrap();
    let path = format!("/api/v1/environments/{}/image-versions", env["id"].as_str().unwrap());
    let names = |l: &Value| -> Vec<String> {
        l["versions"].as_array().unwrap().iter().map(|v| v["version"].as_str().unwrap().to_owned()).collect()
    };

    let (s, l) = admin.get(&format!("{path}?image=postgres:17.7")).await;
    assert_eq!(s, StatusCode::OK, "{l}");
    assert_eq!(names(&l), ["17.10", "17.7"], "newest first, without moving tags: {l}");
    let (_, l) = admin.get(&format!("{path}?image=postgres:17.10-alpine")).await;
    assert_eq!(names(&l), ["18.1-alpine", "17.10-alpine"], "{l}");

    // A registry outside the allowed list is not asked.
    let (s, e) = admin.get(&format!("{path}?image=registry.example.test/shop/web:1")).await;
    assert!(s.is_client_error(), "{e}");

    let anonymous = Client::anonymous(&h.base);
    assert_eq!(anonymous.get(&format!("{path}?image=postgres")).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_template_takes_another_image_version_and_keeps_its_secrets_on_the_server() {
    let h = start().await;
    let admin = admin(&h).await;
    let node = node_with(&h, "lab-a", "docker", "stable", &[]).await;
    let (_, cluster) = admin.post("/api/v1/clusters", json!({"name": "shop"})).await;
    let (_, project) = admin.post("/api/v1/projects", json!({"name": "web"})).await;
    let new = json!({"name": "shop-uat", "cluster_id": cluster["id"], "project_id": project["id"]});
    let (_, env) = admin.post("/api/v1/environments", new).await;
    let t = forge_catalog::stack_templates::find("postgres").unwrap();
    let old = t.compose.lines().find(|l| l.contains("image:")).unwrap();
    let (before, _) = old.rsplit_once(':').unwrap();
    let content = t.compose.replace(old, &format!("{before}:17.9"));
    let body = json!({"template": "postgres", "environment_id": env["id"], "server_id": node.id, "name": "db", "content": content});
    let (s, r) = admin.post("/api/v1/stacks/from-template", body).await;
    assert_eq!(s, StatusCode::CREATED, "{r}");
    let (_, stack) = admin.get(&format!("/api/v1/stacks/{}", r["stack"]["id"].as_str().unwrap())).await;
    assert!(stack.to_string().contains(":17.9"), "{stack}");
    assert!(!r["stack"]["env_keys"].as_array().unwrap().is_empty(), "the secrets were generated: {r}");
}
