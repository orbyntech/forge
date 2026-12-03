//! Step-up and authenticator changes.

use reqwest::{Method, StatusCode};
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn step_up_turns_a_session_into_an_mfa_session() {
    use forge_identity::totp;
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let (s, r) = admin.post("/api/v1/auth/step-up", json!({"code": "123456"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "no authenticator enrolled yet: {r}");

    let (_, t) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();
    let now = || {
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
    };

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    let code = || format!("{:06}", totp::code_at(&secret, now()));
    clear_of_step_boundary().await;
    let previous = format!("{:06}", totp::code_at(&secret, now() - 30));
    let (s, _) = admin
        .post("/api/v1/auth/totp/confirm", json!({"password": PASSWORD, "secret": t["secret"], "code": previous}))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    // A guarded action names the missing step-up instead of a bare denial.
    let (s, e) = admin
        .post("/api/v1/nodes/probe", json!({"host": "10.0.0.1", "port": 22, "username": "x", "password": "y"}))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert_eq!(e["title"], "step_up_required", "{e}");

    let (s, _) = admin.post("/api/v1/auth/step-up", json!({"code": "000000"})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, r) = admin.post("/api/v1/auth/step-up", json!({"code": code()})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    admin.csrf = r["csrf_token"].as_str().map(str::to_owned);
    let (_, me) = admin.get("/api/v1/me").await;
    assert_eq!(me["mfa"], true);
}

/// Security review (#13 inventory): a session or token alone must not add
/// or replace an authenticator, or a stolen non-MFA token could set a
/// secret it knows and step itself up to MFA.
#[tokio::test]
async fn an_authenticator_needs_the_password_first_and_mfa_to_replace() {
    use forge_identity::totp;
    let h = start().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let now = || {
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
    };
    let (_, t) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();
    let code = |s: &[u8]| format!("{:06}", totp::code_at(s, now()));

    // API keys never set up an authenticator.
    let (_, created) = admin.post("/api/v1/api-keys", json!({"name": "ci", "expires_days": 1})).await;
    let mut key = Client::anonymous(&h.base);
    key.bearer = created["secret"].as_str().map(str::to_owned);

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    let previous = format!("{:06}", totp::code_at(&secret, now() - 30));
    let body = json!({"password": PASSWORD, "secret": t["secret"], "code": previous});
    assert_eq!(key.post("/api/v1/auth/totp/confirm", body.clone()).await.0, StatusCode::FORBIDDEN);

    // First factor: the current password is required.
    let (s, e) = admin.post("/api/v1/auth/totp/confirm", json!({"secret": t["secret"], "code": code(&secret)})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "{e}");
    assert_eq!(e["title"], "password_required", "{e}");
    let wrong = json!({"password": "not it", "secret": t["secret"], "code": code(&secret)});
    assert_eq!(admin.post("/api/v1/auth/totp/confirm", wrong).await.0, StatusCode::UNAUTHORIZED);

    // Work out the previous code again just before it is used: computed
    // earlier, a 30-second step boundary in between makes it two steps old,
    // outside the drift, and the confirm answers 401 (seen once in CI).
    clear_of_step_boundary().await;
    let previous = format!("{:06}", totp::code_at(&secret, now() - 30));
    let body = json!({"password": PASSWORD, "secret": t["secret"], "code": previous});
    assert_eq!(admin.post("/api/v1/auth/totp/confirm", body).await.0, StatusCode::NO_CONTENT);

    // Replacing it: the password is not enough, the session must be MFA-verified.
    let (_, t2) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret2 = totp::base32_decode(t2["secret"].as_str().unwrap()).unwrap();
    let replace = json!({"password": PASSWORD, "secret": t2["secret"], "code": code(&secret2)});
    let (s, e) = admin.post("/api/v1/auth/totp/confirm", replace).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    assert_eq!(e["title"], "step_up_required", "{e}");
    let (s, r) = admin.post("/api/v1/auth/step-up", json!({"code": code(&secret)})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    admin.csrf = r["csrf_token"].as_str().map(str::to_owned);
    let replace = json!({"secret": t2["secret"], "code": code(&secret2)});
    assert_eq!(admin.post("/api/v1/auth/totp/confirm", replace).await.0, StatusCode::NO_CONTENT);
    let (_, entries) = admin.get("/api/v1/audit?limit=50").await;
    assert!(entries.to_string().contains("auth.totp.enroll"), "{entries}");
}

/// Review of the fix above: with MFA turned off for the server every session
/// counts as MFA-verified for authorization, but changing a factor still
/// needs a session that verified one itself.
#[tokio::test]
async fn with_mfa_off_a_stolen_session_still_cannot_replace_a_factor() {
    use forge_identity::totp;
    let h = start_configured(|c| c.security.require_mfa = false).await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let now = || {
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
    };
    let code = |s: &[u8], at: i64| format!("{:06}", totp::code_at(s, at));
    let (_, t) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret = totp::base32_decode(t["secret"].as_str().unwrap()).unwrap();

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    let first = json!({"password": PASSWORD, "secret": t["secret"], "code": code(&secret, now() - 30)});
    assert_eq!(admin.post("/api/v1/auth/totp/confirm", first).await.0, StatusCode::NO_CONTENT);
    let (_, me) = admin.get("/api/v1/me").await;
    assert_eq!(me["mfa"], true, "MFA off: the session counts as verified for authorization");

    // The same (stolen) session cannot swap the authenticator or strip a passkey.
    let (_, t2) = admin.post("/api/v1/auth/totp", json!({})).await;
    let secret2 = totp::base32_decode(t2["secret"].as_str().unwrap()).unwrap();
    let replace = json!({"password": PASSWORD, "secret": t2["secret"], "code": code(&secret2, now())});
    let (s, e) = admin.post("/api/v1/auth/totp/confirm", replace).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");
    assert_eq!(e["title"], "step_up_required", "{e}");
    let (s, e) = admin.call(Method::DELETE, "/api/v1/me/passkeys/any", None).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{e}");

    // With proof of the current factor (step-up), it works.
    let (s, r) = admin.post("/api/v1/auth/step-up", json!({"code": code(&secret, now())})).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    admin.csrf = r["csrf_token"].as_str().map(str::to_owned);
    let replace = json!({"secret": t2["secret"], "code": code(&secret2, now())});
    assert_eq!(admin.post("/api/v1/auth/totp/confirm", replace).await.0, StatusCode::NO_CONTENT);
}

/// Waits until at least 5 seconds remain in the current 30-second TOTP step,
/// so a "previous" code computed next is still one step old, inside the
/// allowed drift, when the server checks it.
async fn clear_of_step_boundary() {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);

    loop {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());

        if secs % 30 < 25 || std::time::Instant::now() > deadline {
            return;
        }

        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}
