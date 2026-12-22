//! Access profiles count like roles: a user who holds only an access
//! profile in the workspace may open the lists any member may open (each row
//! still filtered by `view`), and the console capabilities follow the
//! profile's actions. A workspace admin names users by login, because
//! `GET /users` needs `user.manage` on the platform.

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::common::*;

/// The admin, MFA-verified (assignments need it).
async fn admin_mfa(h: &Harness) -> Client {
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;

    admin
}

/// A signed-in user with no role binding.
async fn plain_user(h: &Harness, email: &str) -> Client {
    h.app.state.identity.create_account(None, Some(email), email, PASSWORD).await.unwrap();

    Client::login(&h.base, email, PASSWORD).await
}

async fn cluster(admin: &Client, name: &str) -> String {
    let (s, c) = admin.post("/api/v1/clusters", json!({ "name": name })).await;
    assert_eq!(s, StatusCode::CREATED, "{c}");

    c["id"].as_str().unwrap().to_owned()
}

async fn caps(c: &Client) -> Value {
    let (s, v) = c.get("/api/v1/me/capabilities").await;
    assert_eq!(s, StatusCode::OK, "{v}");

    v
}

const MEMBER_LISTS: [&str; 5] =
    ["/api/v1/clusters", "/api/v1/sites", "/api/v1/certificates", "/api/v1/names/suffix", "/api/v1/service-ports"];

#[tokio::test]
async fn a_profile_on_one_cluster_opens_the_member_lists_and_its_capabilities() {
    let h = start().await;
    let admin = admin_mfa(&h).await;
    let lab = cluster(&admin, "lab").await;
    cluster(&admin, "other").await;
    let (s, p) =
        admin.post("/api/v1/access/profiles", json!({ "name": "Shell", "actions": ["view", "terminal.open"] })).await;
    assert_eq!(s, StatusCode::CREATED, "{p}");

    let holder = plain_user(&h, "holder@example.com").await;
    let stranger = plain_user(&h, "stranger@example.com").await;

    for path in MEMBER_LISTS {
        assert_eq!(holder.get(path).await.0, StatusCode::FORBIDDEN, "{path} before the assignment");
    }

    let body = json!({ "login": "holder@example.com", "profile_id": p["id"], "scope": format!("cluster:{lab}") });
    let (s, a) = admin.post("/api/v1/access/assignments", body).await;
    assert_eq!(s, StatusCode::CREATED, "{a}");

    for path in MEMBER_LISTS {
        let (s, v) = holder.get(path).await;
        assert_eq!(s, StatusCode::OK, "{path}: {v}");
    }

    // Each cluster is still filtered by `view` on it.
    let (_, list) = holder.get("/api/v1/clusters").await;
    let names: Vec<&str> = list.as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    assert_eq!(names, vec!["lab"]);

    // The console shows what the profile grants, and nothing more.
    let c = caps(&holder).await;
    assert_eq!((c["fleet_view"].clone(), c["terminal"].clone()), (json!(true), json!(true)), "{c}");

    for off in ["sftp_access", "package_install", "software_updates", "tunnels", "users_manage", "access_manage"] {
        assert_eq!(c[off], json!(false), "{off}: {c}");
    }

    // Someone with neither a role nor a profile stays out.
    for path in MEMBER_LISTS {
        assert_eq!(stranger.get(path).await.0, StatusCode::FORBIDDEN, "{path}");
    }

    let c = caps(&stranger).await;
    assert_eq!((c["fleet_view"].clone(), c["terminal"].clone()), (json!(false), json!(false)), "{c}");
}

#[tokio::test]
async fn a_workspace_admin_grants_and_reads_effective_access_by_login() {
    let h = start().await;
    let ws = format!("workspace:{}", h.default_org);
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let mut wsa = user_with_role(&h, &admin, "wsa@example.com", "workspace_admin", &ws).await;
    step_up(&mut wsa).await;
    let target = plain_user(&h, "target@example.com").await;
    let stranger = plain_user(&h, "stranger@example.com").await;

    // The account list is the platform's: the CLI no longer reads it.
    assert_eq!(wsa.get("/api/v1/users").await.0, StatusCode::FORBIDDEN);

    // `forge access grant target@example.com operator workspace:<id>`.
    let body = json!({ "login": "target@example.com", "role": "operator", "scope": ws });
    let (s, b) = wsa.post("/api/v1/role-bindings", body).await;
    assert_eq!(s, StatusCode::CREATED, "{b}");

    // `forge access effective target@example.com workspace:<id>`.
    let path = |login: &str| format!("/api/v1/access/effective?login={}&scope={ws}", login.replace('@', "%40"));
    let (s, e) = wsa.get(&path("target@example.com")).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    assert_eq!(e["user_id"], b["user_id"]);
    let allowed = |v: &Value, action: &str| {
        v["actions"].as_array().unwrap().iter().any(|a| a["action"] == action && a["allowed"] == true)
    };
    assert!(allowed(&e, "server.manage"), "operator holds it: {e}");

    // An unknown login is 404 for the admin; anyone else is refused before
    // the lookup shows, so it tells them nothing.
    assert_eq!(wsa.get(&path("nobody@example.com")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.get(&path("nobody@example.com")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(stranger.get(&path("target@example.com")).await.0, StatusCode::FORBIDDEN);

    // Asking about oneself by login needs nothing.
    assert_eq!(target.get(&path("target@example.com")).await.0, StatusCode::OK);

    // Exactly one of `user_id` and `login`.
    let id = b["user_id"].as_str().unwrap();
    let both = format!("/api/v1/access/effective?user_id={id}&login=target%40example.com&scope={ws}");
    assert_eq!(wsa.get(&both).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(wsa.get(&format!("/api/v1/access/effective?scope={ws}")).await.0, StatusCode::UNPROCESSABLE_ENTITY);
}
