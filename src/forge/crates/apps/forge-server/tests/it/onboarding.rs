//! Assisted onboarding, the installer's terminal account and vaulted
//! credentials: the answers for each refusal, status and body, pinned
//! before the logic moved into `forge_nodes::onboarding`.

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::{ADMIN_EMAIL, Client, PASSWORD, clear_of_step_boundary, start};

/// The problem body the API answers a refusal with.
fn problem(status: StatusCode, code: &str, detail: &str) -> Value {
    json!({
        "type": format!("https://docs.orbyn.dev/errors/{code}"),
        "title": code,
        "status": status.as_u16(),
        "detail": detail,
    })
}

async fn step_up(c: &mut Client) {
    use forge_identity::totp;
    let (_, t) = c.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    let code = |offset: i64| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        format!("{:06}", totp::code_at(&secret, i64::try_from(now).unwrap() + offset))
    };
    clear_of_step_boundary().await;
    let enroll = json!({"password": PASSWORD, "secret": t["secret"], "code": code(-30)});
    let (s, _) = c.post("/api/v1/auth/totp/confirm", enroll).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, r) = c.post("/api/v1/auth/step-up", json!({"code": code(0)})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    c.csrf = r["csrf_token"].as_str().map(str::to_owned);
}

#[tokio::test]
async fn onboarding_refusals_answer_as_before() {
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let bad = |detail: &str| problem(StatusCode::BAD_REQUEST, "bad_request", detail);

    let (s, e) = admin.post("/api/v1/nodes/probe", json!({ "host": "bad host!" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    assert_eq!(e, bad("invalid host"));

    let onboard = |patch: Value| {
        let mut body = json!({ "host": "192.0.2.10", "username": "ops", "host_key_fingerprint": "SHA256:x",
            "auth": { "type": "password", "password": "secret-value" } });
        body.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        body
    };
    let account = "terminal account `root` is not allowed: use 1-32 of a-z, 0-9, `_` and `-`, starting with a letter or `_`, and not a system name";
    let cases = [
        (json!({ "host_key_fingerprint": "MD5:x" }), bad("confirm the host key fingerprint from the probe first")),
        (json!({ "host": "bad host!" }), bad("invalid host")),
        (json!({ "username": "Root" }), bad("invalid username")),
        (json!({ "terminal_account": "root" }), bad(account)),
    ];

    for (patch, want) in &cases {
        let (s, e) = admin.post("/api/v1/nodes/onboard", onboard(patch.clone())).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
        assert_eq!(&e, want);
    }

    for patch in [
        json!({ "cluster_id": forge_core::ClusterId::new() }),
        json!({ "environment_id": forge_core::EnvironmentId::new() }),
    ] {
        let (s, e) = admin.post("/api/v1/nodes/onboard", onboard(patch)).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    }

    // Nothing was written to the vault.
    let (_, secrets) = admin.get("/api/v1/secrets").await;
    assert_eq!(secrets, json!([]));

    // A valid request starts the bootstrap job.
    let (s, r) = admin.post("/api/v1/nodes/onboard", onboard(json!({ "keep_credential": true }))).await;
    assert_eq!(s, StatusCode::ACCEPTED, "{r}");
    assert_eq!(r.as_object().unwrap().keys().collect::<Vec<_>>(), ["job"]);
    assert_eq!(r["job"]["kind"], "node.bootstrap", "{r}");

    // The installer checks the terminal account the same way.
    let resp = reqwest::get(format!("{}/install.sh?terminal_account=root", h.base)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(resp.json::<Value>().await.unwrap(), bad(account));

    let (s, e) = admin.call(Method::DELETE, &format!("/api/v1/secrets/{}", forge_core::SecretId::new()), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "{e}");
    assert_eq!(e, problem(StatusCode::NOT_FOUND, "not_found", "secret not found"));
}
