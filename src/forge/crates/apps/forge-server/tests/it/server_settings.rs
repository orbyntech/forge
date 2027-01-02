//! Server settings: the runtime public address (D-120) and the MFA policy
//! (D-285).

use reqwest::StatusCode;
use serde_json::json;

use crate::common::*;

/// Platform admins set it with MFA; it is validated, audited with the old
/// and new value, and the generic settings editor cannot bypass it. Others
/// cannot read or change it. Clearing goes back to `public_url`.
#[tokio::test]
async fn the_public_address_is_a_validated_audited_platform_setting() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    let (s, v) = admin.get("/api/v1/server/settings").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let configured = v["config"]["public_url"].as_str().unwrap().trim_end_matches('/').to_owned();
    assert_eq!(v["public_address"]["source"], "config", "{v}");
    assert_eq!(v["public_address"]["effective"].as_str(), Some(configured.as_str()), "{v}");
    assert!(v["config"]["trusted_proxies"].is_array(), "{v}");

    // Without MFA: refused and audited.
    let (s, e) = admin.put("/api/v1/server/public-address", json!({ "value": "https://forge.example.com" })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    // The generic editor refuses `server.` keys.
    let (s, _) = admin.put("/api/v1/settings/server.public_address", json!({ "value": "https://evil.test" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    step_up(&mut admin).await;

    for bad in [
        "forge.example.com",
        "ftp://forge.example.com",
        "https://forge.example.com/forge",
        "https://u:p@forge.example.com",
        "https://forge.example.com/?x=1",
        "javascript:alert(1)",
    ] {
        let (s, body) = admin.put("/api/v1/server/public-address", json!({ "value": bad })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad:?}: {body}");
    }

    let (s, v) = admin.put("/api/v1/server/public-address", json!({ "value": "https://Forge.Example.com/" })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!((v["effective"].as_str(), v["source"].as_str()), (Some("https://forge.example.com"), Some("setting")));
    assert_eq!(v["https"], true);
    let origins: Vec<&str> = v["allowed_origins"].as_array().unwrap().iter().filter_map(|o| o.as_str()).collect();
    assert!(origins.contains(&"https://forge.example.com"), "{v}");
    assert!(origins.contains(&configured.as_str()), "the direct address stays allowed: {v}");

    let (_, log) = admin.get("/api/v1/audit?action=server.public_address.update").await;
    let log = log.as_array().unwrap();
    let ok = log.iter().find(|e| e["outcome"] == "success").unwrap();
    assert_eq!(ok["details"]["to"], "https://forge.example.com", "{ok}");
    assert!(log.iter().any(|e| e["outcome"] == "denied"), "{log:?}");

    // A workspace operator can neither read nor change it.
    let mut op =
        user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{}", h.default_org)).await;
    let (s, _) = op.get("/api/v1/server/settings").await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    step_up(&mut op).await;
    let (s, _) = op.put("/api/v1/server/public-address", json!({ "value": "https://evil.test" })).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Clearing goes back to public_url.
    let (s, v) = admin.call(reqwest::Method::DELETE, "/api/v1/server/public-address", None).await;
    assert_eq!((s, v["source"].as_str()), (StatusCode::OK, Some("config")), "{v}");
    assert_eq!(v["effective"].as_str(), Some(configured.as_str()));
    h.app.stop().await;
}

/// An MFA-guarded call: probing a node needs `server.enroll` with MFA.
async fn guarded(h: &Harness, secret: &serde_json::Value) -> (StatusCode, serde_json::Value) {
    let mut c = Client::anonymous(&h.base);
    c.bearer = Some(secret.as_str().unwrap().to_owned());

    c.post("/api/v1/nodes/probe", json!({ "host": "127.0.0.1", "port": 1 })).await
}

/// A platform admin switches "require MFA" at runtime (D-285): it applies
/// to the next request without a restart, turning it on needs a factor of
/// your own, others cannot change it, and every attempt is audited.
#[tokio::test]
async fn a_platform_admin_switches_the_mfa_policy_at_runtime() {
    let h = start_configured(|c| c.security.require_mfa = false).await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;

    let (s, v) = admin.get("/api/v1/server/settings").await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["mfa"], json!({ "required": false, "source": "config", "configured": false, "setting": null }));

    // A plain API key passes the guardrail while MFA is off.
    let (s, key) = admin.post("/api/v1/api-keys", json!({ "name": "plain" })).await;
    assert_eq!(s, StatusCode::CREATED, "{key}");
    let (s, e) = guarded(&h, &key["secret"]).await;
    assert_ne!(e["title"].as_str(), Some("step_up_required"), "{s} {e}");

    // Turning it on without a factor of your own is refused and audited.
    let (s, e) = admin.put("/api/v1/server/mfa", json!({ "required": true })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::CONFLICT, Some("mfa_not_enrolled")), "{e}");
    assert!(!h.app.state.sign_in.mfa_policy.required());

    // The generic editor refuses the key.
    let (s, _) = admin.put("/api/v1/settings/server.require_mfa", json!({ "value": "false" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // A workspace operator cannot change it.
    let op = user_with_role(&h, &admin, "op@example.com", "operator", &format!("workspace:{}", h.default_org)).await;
    let (s, _) = op.put("/api/v1/server/mfa", json!({ "required": false })).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // With an authenticator it turns on, at once: the same key now needs MFA.
    step_up(&mut admin).await;
    let (s, v) = admin.put("/api/v1/server/mfa", json!({ "required": true })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v, json!({ "required": true, "source": "setting", "configured": false, "setting": true }));
    let (s, e) = guarded(&h, &key["secret"]).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    let (_, caps) = Client::anonymous(&h.base).get("/api/capabilities").await;
    let cap = caps["capabilities"].as_array().unwrap().iter().find(|c| c["id"] == "security.mfa_required").cloned();
    assert_eq!(cap.map(|c| c["enabled"].clone()), Some(json!(true)), "{caps}");
    let (_, settings) = admin.get("/api/v1/settings").await;
    assert_eq!(settings["auth"]["mfa_required"], true, "{settings}");

    // The operator, without MFA, is now asked to step up first.
    let (s, e) = op.put("/api/v1/server/mfa", json!({ "required": false })).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");

    // Off again: the key passes once more.
    let (s, v) = admin.put("/api/v1/server/mfa", json!({ "required": false })).await;
    assert_eq!((s, v["required"].as_bool()), (StatusCode::OK, Some(false)), "{v}");
    let (s, e) = guarded(&h, &key["secret"]).await;
    assert_ne!(e["title"].as_str(), Some("step_up_required"), "{s} {e}");

    let (_, log) = admin.get("/api/v1/audit?action=server.mfa_required.update").await;
    let log = log.as_array().unwrap();
    assert!(log.iter().any(|e| e["outcome"] == "denied"), "{log:?}");
    let on = log.iter().find(|e| e["outcome"] == "success" && e["details"]["to"] == true).unwrap();
    assert_eq!(on["details"]["from"], false, "{on}");
    h.app.stop().await;
}

/// D-299: the branding is public to read, changed by a platform admin with
/// MFA, audited without the image, and can be reset. The logo is served so
/// that an SVG opened by itself runs nothing.
#[tokio::test]
async fn the_branding_is_public_and_a_platform_admin_changes_it() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let anyone = Client::anonymous(&h.base);

    let (s, v) = anyone.get("/api/v1/branding").await;
    assert_eq!((s, v["app_name"].as_str(), v["custom"].as_bool()), (StatusCode::OK, Some("Orbyn Forge"), Some(false)));
    let logo = format!("{}/api/v1/branding/logo", h.base);
    assert_eq!(reqwest::get(&logo).await.unwrap().status(), StatusCode::NOT_FOUND);

    // `<svg xmlns="http://www.w3.org/2000/svg"/>`
    let svg = "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";
    let body = json!({ "app_name": "Acme Cloud", "tagline": "platform", "logo": svg });
    let (s, _) = anyone.put("/api/v1/server/branding", body.clone()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, e) = admin.put("/api/v1/server/branding", body.clone()).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");

    step_up(&mut admin).await;
    let (s, _) = admin.put("/api/v1/server/branding", json!({ "logo": "data:text/html;base64,PGI+" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = admin.put("/api/v1/server/branding", body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!((v["browser_title"].as_str(), v["custom"].as_bool()), (Some("Acme Cloud"), Some(true)), "{v}");
    assert_eq!(anyone.get("/api/v1/branding").await.1, v);

    let r = reqwest::get(&logo).await.unwrap();
    assert_eq!(r.headers()["content-type"], "image/svg+xml");
    assert!(r.headers()["content-security-policy"].to_str().unwrap().starts_with("sandbox"));

    let (_, log) = admin.get("/api/v1/audit?action=server.branding.update").await;
    assert!(log.to_string().contains("Acme Cloud") && !log.to_string().contains("PHN2Zy"), "{log}");
    let (_, all) = admin.get("/api/v1/settings").await;
    assert!(!all.to_string().contains("PHN2Zy"), "the generic settings leave the image out");

    let (s, v) = admin.call(reqwest::Method::DELETE, "/api/v1/server/branding", None).await;
    assert_eq!((s, v["custom"].as_bool()), (StatusCode::OK, Some(false)), "{v}");
    assert_eq!(reqwest::get(&logo).await.unwrap().status(), StatusCode::NOT_FOUND);
}

/// D-304: the time zone of emails is set by a platform admin with MFA,
/// checked, audited and can go back to UTC.
#[tokio::test]
async fn a_platform_admin_sets_the_time_zone_of_emails() {
    const PATH: &str = "/api/v1/server/timezone";
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (_, v) = admin.get("/api/v1/server/settings").await;
    assert_eq!(v["timezone"]["name"], "UTC", "{v}");

    let (s, e) = admin.put(PATH, json!({ "name": "Asia/Karachi" })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::FORBIDDEN, Some("step_up_required")), "{e}");
    step_up(&mut admin).await;
    let (s, _) = admin.put(PATH, json!({ "name": "Mars/Base" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v) = admin.put(PATH, json!({ "name": "Asia/Karachi" })).await;
    assert_eq!((s, v["name"].as_str()), (StatusCode::OK, Some("Asia/Karachi")), "{v}");
    let example = v["example"].as_str().unwrap();
    assert!(example.contains("Asia/Karachi (UTC+05:00)") && example.ends_with(" UTC"), "{example}");
    assert_eq!(admin.get("/api/v1/server/settings").await.1["timezone"]["name"], "Asia/Karachi");

    let (_, log) = admin.get("/api/v1/audit?action=server.timezone.update").await;
    assert_eq!(log[0]["details"], json!({ "from": "UTC", "to": "Asia/Karachi" }), "{log}");
    assert_eq!(log[1]["outcome"], "failure", "{log}");
    let (s, v) = admin.call(reqwest::Method::DELETE, PATH, None).await;
    assert_eq!((s, v["name"].as_str()), (StatusCode::OK, Some("UTC")), "{v}");
}
