//! The search language of `GET /logs` (D-345) from the query string to the
//! events, and what the names in it and the property list give away.
#![cfg(unix)]

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::analytics_worker::{require_or_skip, running, start_with_worker};
use crate::common::*;

/// Percent-encodes a search for the query string.
fn enc(s: &str) -> String {
    s.bytes().map(|b| format!("%{b:02X}")).collect()
}

/// The messages `client` finds with `q`, oldest first.
async fn found(client: &Client, q: &str) -> Vec<String> {
    let (s, page) = client.get(&format!("/api/v1/logs?q={}", enc(q))).await;
    assert_eq!(s, StatusCode::OK, "{q}: {page}");
    let mut out: Vec<String> =
        page["events"].as_array().unwrap().iter().map(|e| e["message"].as_str().unwrap().to_owned()).collect();
    out.reverse();

    out
}

/// Service `api` in `environment` with two events that name it; its id.
async fn api_in(h: &Harness, admin: &Client, environment: &Value) -> String {
    let body = json!({ "environment_id": environment["id"], "name": "api", "runtime": "systemd", "command": "python3 app.py" });
    let (s, service) = admin.post("/api/v1/services", body).await;
    assert_eq!(s, StatusCode::CREATED, "{service}");
    let id = service["id"].as_str().unwrap().to_owned();
    let (s, key) = admin.post(&format!("/api/v1/services/{id}/log-keys"), json!({ "name": "test" })).await;
    assert_eq!(s, StatusCode::CREATED, "{key}");
    let name = environment["name"].as_str().unwrap();
    let lines = [
        json!({ "@t": "2026-10-15T22:30:00Z", "@m": format!("{name} order placed"), "Customer": "acme", "Status": 200 }),
        json!({ "@t": "2026-10-16T09:00:00Z", "@m": format!("{name} payment failed"), "@l": "Security",
            "Customer": "globex", "Status": 503, format!("Only-{name}"): true }),
    ];
    let r = reqwest::Client::new()
        .post(format!("{}/api/events/raw?clef", h.base))
        .header("X-Seq-ApiKey", key["token"].as_str().unwrap())
        .body(lines.map(|l| l.to_string()).join("\n"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::CREATED);

    id
}

#[tokio::test]
async fn a_search_reads_conditions_and_names_only_what_the_caller_may_read() {
    let Some(bin) = require_or_skip() else { return };
    let h = start_with_worker(bin, 2048).await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    running(&admin, None).await;
    let (_, cluster) = admin.post("/api/v1/clusters", json!({ "name": "lab" })).await;
    let (_, project) = admin.post("/api/v1/projects", json!({ "name": "shop" })).await;
    let mut ids = Vec::new();

    for name in ["staging", "production"] {
        let body = json!({ "name": name, "cluster_id": cluster["id"], "project_id": project["id"] });
        let (s, environment) = admin.post("/api/v1/environments", body).await;
        assert_eq!(s, StatusCode::CREATED, "{environment}");
        ids.push(api_in(&h, &admin, &environment).await);
    }

    // Words, comparisons, groups and names of places.
    assert_eq!(found(&admin, "failed staging").await, ["staging payment failed"], "words in any order");
    assert_eq!(found(&admin, "Status >= 500 AND @Environment = 'production'").await, ["production payment failed"]);
    assert_eq!(found(&admin, "(Customer = 'acme' OR @Level = 'Security') AND @Environment = 'staging'").await.len(), 2);
    assert_eq!(found(&admin, "@Project = 'shop' AND NOT Status = 200").await.len(), 2);
    assert!(found(&admin, "@Service = 'web'").await.is_empty());

    // A date without an offset is the caller's: 16 October starts at 22:00
    // UTC two hours east of it.
    let from = format!("/api/v1/logs?q={}", enc("@Timestamp >= '2026-10-16'"));
    let (_, utc) = admin.get(&from).await;
    let (_, east) = admin.get(&format!("{from}&utc_offset=120")).await;
    assert_eq!((utc["events"].as_array().unwrap().len(), east["events"].as_array().unwrap().len()), (2, 4));

    // The application's own level name comes back beside the nearest level,
    // not among the properties.
    let (_, page) = admin.get(&format!("/api/v1/logs?q={}", enc("@Level = 'security' AND staging"))).await;
    let event = &page["events"][0];
    assert_eq!((event["level"].as_str(), event["level_name"].as_str()), (Some("Information"), Some("Security")));
    assert!(event["properties"].get("@l").is_none(), "{event}");

    // A mistake says what is wrong and where, in the list and the chart.
    for path in ["logs", "logs/histogram"] {
        let (s, e) = admin.get(&format!("/api/v1/{path}?q={}", enc("Status >= 500 AND ("))).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{path}: {e}");
        assert!(e["detail"].as_str().unwrap().contains("(character "), "{path}: {e}");
    }

    // Somebody who may read one of the two services finds, and is offered,
    // nothing of the other.
    let body = json!({ "name": "Log reader", "actions": ["view", "log.read"] });
    let (_, profile) = admin.post("/api/v1/access/profiles", body).await;
    let login = "reader@example.com";
    h.app.state.identity.create_account(None, Some(login), login, PASSWORD).await.unwrap();
    let reader = Client::login(&h.base, login, PASSWORD).await;
    let grant = json!({ "login": login, "profile_id": profile["id"], "scope": format!("service:{}", ids[0]) });
    assert_eq!(admin.post("/api/v1/access/assignments", grant).await.0, StatusCode::CREATED);

    assert_eq!(found(&reader, "@Environment = 'staging'").await.len(), 2);
    assert_eq!(found(&reader, "Status > 0").await, ["staging order placed", "staging payment failed"]);

    for q in ["@Environment = 'production'", "@Environment != 'staging'", "Status > 0 OR @Environment = 'production'"] {
        assert!(found(&reader, q).await.iter().all(|m| m.starts_with("staging")), "{q}");
    }

    let names = |v: &Value| -> Vec<String> {
        v["properties"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect()
    };
    let (s, all) = admin.get("/api/v1/logs/properties").await;
    assert_eq!(s, StatusCode::OK, "{all}");
    assert_eq!(all["levels"], json!([{ "value": "Security", "count": 2 }]), "{all}");
    assert!(names(&all).contains(&"Only-production".to_owned()), "{all}");
    let (s, own) = reader.get("/api/v1/logs/properties?q=Status%20%3E%3E").await;
    assert_eq!(s, StatusCode::OK, "the search text is not read: {own}");
    assert!(names(&own).contains(&"Only-staging".to_owned()), "{own}");
    assert!(!names(&own).contains(&"Only-production".to_owned()), "{own}");
    let (s, _) = reader.get(&format!("/api/v1/logs/properties?services={}", ids[1])).await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN, "{s}");

    // Values are counted over every event the search selects, and names of
    // places come only from what the caller may read.
    let count = |v: &Value| -> Vec<(String, u64)> {
        let list = v["values"].as_array().unwrap_or_else(|| panic!("{v}"));
        list.iter().map(|x| (x["value"].as_str().unwrap().to_owned(), x["count"].as_u64().unwrap())).collect()
    };
    let pair = |v: &str, n| (v.to_owned(), n);
    let (_, all) = admin.get("/api/v1/logs/values?name=Customer").await;
    assert_eq!(count(&all), [pair("acme", 2), pair("globex", 2)]);
    let only = format!("/api/v1/logs/values?name=Only-staging&q={}", enc("Status = 503"));
    let (_, one) = admin.get(&only).await;
    assert_eq!((count(&one), &one["missing"], &one["distinct"]), (vec![pair("true", 1)], &json!(1), &json!(1)));
    let (_, places) = admin.get("/api/v1/logs/values?name=@Environment").await;
    assert_eq!(count(&places), [pair("production", 2), pair("staging", 2)]);
    let (_, services) = admin.get("/api/v1/logs/values?name=@Service").await;
    assert_eq!(count(&services), [pair("api", 4)], "two services of one name");
    let (_, own) = reader.get("/api/v1/logs/values?name=@Environment").await;
    assert_eq!(count(&own), [pair("staging", 2)]);

    for name in ["", "@Timestamp", "@Nope"] {
        let (s, e) = admin.get(&format!("/api/v1/logs/values?name={name}")).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{name}: {e}");
    }

    exports(&admin, &reader, &ids).await;
    h.app.stop().await;
}

/// An export holds what the search shows, and is audited.
async fn exports(admin: &Client, reader: &Client, ids: &[String]) {
    let failed = enc("Status = 503 AND @Timestamp < now() - 1h");
    let (s, csv) = admin.get(&format!("/api/v1/logs/export?format=csv&q={failed}")).await;
    assert_eq!(s, StatusCode::OK, "{csv}");
    let csv = csv.as_str().unwrap_or_else(|| panic!("{csv}"));
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3, "{csv}");
    assert_eq!(lines[0], format!("\u{feff}{}", forge_telemetry::log_export::CSV_HEADER));
    assert!(lines[1..].iter().any(|l| l.starts_with("2026-10-16 09:00:00.000,Security,shop,staging,api,")), "{csv}");

    let path = "/api/v1/logs/export?format=ndjson";
    let (_, own) = reader.get(path).await;
    let own: Vec<Value> = own.as_str().unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(own.len(), 2);
    assert!(own.iter().all(|e| e["environment"] == "staging" && e["service"] == "api"), "{own:?}");
    let (s, _) = reader.get(&format!("{path}&services={}", ids[1])).await;
    assert!(s == StatusCode::NOT_FOUND || s == StatusCode::FORBIDDEN, "{s}");
    let (s, e) = admin.get(&format!("{path}&q={}", enc("Status = "))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a mistake is an answer, not a file: {e}");

    let (_, audit) = admin.get("/api/v1/audit?action=logs.export").await;
    let text = audit.to_string();
    assert!(text.contains("Status = 503") && text.contains("ndjson"), "{text}");
}
