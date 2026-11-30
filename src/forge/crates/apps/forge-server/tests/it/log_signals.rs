//! Log signals: save, list, rename, delete, validation and isolation.
#![allow(clippy::unwrap_used)] // test code

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD, start, user_with_role};

async fn names(c: &Client) -> Vec<String> {
    let (s, b) = c.get("/api/v1/me/log-signals").await;
    assert_eq!(s, StatusCode::OK, "{b}");

    b["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_owned()).collect()
}

async fn save(c: &Client, body: Value) -> (StatusCode, Value) {
    c.post("/api/v1/me/log-signals", body).await
}

#[tokio::test]
async fn signals_save_list_rename_delete_and_stay_private() {
    let h = start().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    // A property filter, as Serilog sends `Worker`, plus levels.
    let (s, created) = save(
        &admin,
        json!({ "name": "  Rotation worker ", "filter": { "q": "Worker=\"pm-rotation\"", "levels": ["Warning", "Error", "Warning"] } }),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    assert_eq!(created["name"], "Rotation worker", "trimmed");
    assert_eq!(created["filter"]["levels"].as_array().unwrap().len(), 2, "repeats dropped: {created}");
    let id = created["id"].as_str().unwrap().to_owned();

    // Refused: a taken name, an empty filter, unknown fields and values.
    let (s, b) = save(&admin, json!({ "name": "Rotation worker", "filter": { "q": "x" } })).await;
    assert_eq!(s, StatusCode::CONFLICT, "{b}");
    assert_eq!(save(&admin, json!({ "name": "Nothing", "filter": { "q": "  " } })).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(
        save(&admin, json!({ "name": "Odd", "filter": { "q": "x", "oops": 1 } })).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        save(&admin, json!({ "name": "Odd", "filter": { "levels": ["Loud"] } })).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        save(&admin, json!({ "name": "Odd", "filter": { "source": "carrier-pigeon" } })).await.0,
        StatusCode::BAD_REQUEST
    );

    let (s, _) = save(&admin, json!({ "name": "Errors", "filter": { "levels": ["Error"] } })).await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(names(&admin).await, ["Errors", "Rotation worker"]);

    // Rename and change the filter.
    let (s, b) = admin
        .call(
            Method::PUT,
            &format!("/api/v1/me/log-signals/{id}"),
            Some(json!({ "name": "Rotation", "filter": { "q": "Worker=rotation" } })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert_eq!(b["filter"]["q"], "Worker=rotation");
    let (s, _) = admin
        .call(
            Method::PUT,
            &format!("/api/v1/me/log-signals/{id}"),
            Some(json!({ "name": "Errors", "filter": { "q": "x" } })),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "renaming onto a taken name");

    // Another user sees none of them and can't touch them.
    let other = user_with_role(&h, &admin, "other@example.com", "auditor", "platform:root").await;
    assert!(names(&other).await.is_empty());
    let (s, _) = other
        .call(
            Method::PUT,
            &format!("/api/v1/me/log-signals/{id}"),
            Some(json!({ "name": "Mine", "filter": { "q": "x" } })),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(
        other.call(Method::DELETE, &format!("/api/v1/me/log-signals/{id}"), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(names(&admin).await, ["Errors", "Rotation"], "the other user's delete changed nothing");

    // Delete, twice (idempotent).
    for _ in 0..2 {
        assert_eq!(
            admin.call(Method::DELETE, &format!("/api/v1/me/log-signals/{id}"), None).await.0,
            StatusCode::NO_CONTENT
        );
    }

    assert_eq!(names(&admin).await, ["Errors"]);

    // Audited.
    let (_, audit) = admin.get("/api/v1/audit?limit=100").await;
    let text = serde_json::to_string(&audit).unwrap();

    for action in ["user.log_signal.create", "user.log_signal.update", "user.log_signal.delete"] {
        assert!(text.contains(action), "missing {action}");
    }

    h.app.stop().await;
}
