//! Password recovery (#56, #57) end to end: the system email channel, a
//! forgotten password reset with an emailed link (with and without an
//! authenticator app), and the offline reset on the server host.

use forge_core::ports::UserRepository;

use super::email::{FakeSmtp, subject};
use super::*;

const NEW_PASSWORD: &str = "a brand new passphrase";

/// The text parts of a captured message, plain text first and then the HTML,
/// transfer encodings undone. The logo is left out.
fn text_parts(data: &str) -> Vec<String> {
    let mut parts = vec![String::new()];

    for line in data.lines() {
        if line.starts_with("--") {
            parts.push(String::new());
        } else if let Some(part) = parts.last_mut() {
            part.push_str(line);
            part.push('\n');
        }
    }

    parts.iter().filter_map(|p| p.split_once("\n\n")).filter_map(|(head, body)| decoded_text(head, body)).collect()
}

/// The body of one part, or `None` when it is not text.
fn decoded_text(head: &str, body: &str) -> Option<String> {
    use base64::Engine as _;
    let head = head.to_ascii_lowercase();

    if !head.contains("content-type: text/") {
        return None;
    }

    if head.contains("content-transfer-encoding: base64") {
        let b64: String = body.lines().collect();

        return Some(String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b64).unwrap()).unwrap());
    }

    // Quoted-printable: soft line breaks and `=3D`.
    if head.contains("content-transfer-encoding: quoted-printable") {
        return Some(body.replace("=\n", "").replace("=3D", "="));
    }

    Some(body.to_owned())
}

/// The plain text and the HTML of a message from the system email.
fn text_and_html(data: &str) -> (String, String) {
    let parts = text_parts(data);
    let [text, html] = parts.as_slice() else { panic!("expected plain text and HTML in {data}") };
    assert!(html.contains("<html"), "{html}");

    (text.clone(), html.clone())
}

/// The token of the reset link in a message.
fn token_in(data: &str, base: &str) -> String {
    let (text, html) = text_and_html(data);
    let prefix = format!("{base}/reset-password#token=");
    let at = text.find(&prefix).unwrap_or_else(|| panic!("no reset link in {text}"));

    let token = text[at + prefix.len()..].split_whitespace().next().unwrap().to_owned();
    assert!(html.contains(&format!("href=\"{prefix}{token}\"")), "the button opens the same link: {html}");

    token
}

async fn capability(h: &Harness) -> bool {
    let (_, v) = Client::anonymous(&h.base).get("/api/capabilities").await;
    v["capabilities"].as_array().unwrap().iter().any(|c| c["id"] == "auth.password_reset" && c["enabled"] == true)
}

/// Asks for a reset link as the sign-in page does.
async fn forgot(h: &Harness, login: &str) -> (StatusCode, Value) {
    let mut body = login_body(&h.base, login, "unused").await;
    body.as_object_mut().unwrap().remove("password");

    Client::anonymous(&h.base).post("/api/v1/auth/password-reset", body).await
}

async fn mails_to(smtp: &FakeSmtp, to: &str, n: usize) -> Vec<String> {
    let rcpt = format!("<{to}>");
    wait_for("the email", 20, || {
        let found: Vec<String> = smtp.mails().into_iter().filter(|m| m.rcpts.contains(&rcpt)).map(|m| m.data).collect();
        async move { (found.len() >= n).then_some(found) }
    })
    .await
}

/// An administrator with an MFA-verified session and the system email set
/// to a fake SMTP server.
async fn with_system_email(h: &Harness) -> (Client, FakeSmtp) {
    with_system_email_replying(h, 250).await
}

/// As [`with_system_email`], with a server that answers every message with
/// `reply`.
async fn with_system_email_replying(h: &Harness, reply: u16) -> (Client, FakeSmtp) {
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let smtp = FakeSmtp::start(&[], reply).await;
    let body = json!({
        "smtp_host": "127.0.0.1",
        "smtp_port": smtp.port,
        "tls": "none",
        "from": "Forge <forge@example.com>",
    });
    let (s, v) = admin.put("/api/v1/server/system-email", body).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("ready")), "{v}");

    (admin, smtp)
}

#[tokio::test]
async fn a_forgotten_password_is_reset_with_an_emailed_link() {
    let h = start_lab().await;
    let state = &h.app.state;
    state.identity.create_account(None, Some("ada@example.com"), "Ada", PASSWORD).await.unwrap();
    let ada = Client::login(&h.base, "ada@example.com", PASSWORD).await;

    // Without a system email channel the link is not offered and nothing
    // is sent, but the answer is the same.
    assert!(!capability(&h).await);
    let (s, before) = forgot(&h, "ada@example.com").await;
    assert_eq!(s, StatusCode::ACCEPTED, "{before}");

    let (admin, smtp) = with_system_email(&h).await;
    assert!(capability(&h).await);
    let (_, settings) = admin.get("/api/v1/server/settings").await;
    assert_eq!(settings["system_email"]["from"], "Forge <forge@example.com>", "{settings}");

    // The test message goes to the administrator.
    let (s, t) = admin.post("/api/v1/server/system-email/test", json!({})).await;
    assert_eq!((s, t["sent"].as_bool(), t["to"].as_str()), (StatusCode::OK, Some(true), Some(ADMIN_EMAIL)), "{t}");
    mails_to(&smtp, ADMIN_EMAIL, 1).await;

    // The generic settings editor cannot change it.
    let (s, _) = admin.put("/api/v1/settings/email.system_smtp", json!({ "value": "x" })).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Known and unknown accounts get the same answer.
    let (s, unknown) = forgot(&h, "nobody@example.com").await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let (s, known) = forgot(&h, "ADA@example.com").await;
    assert_eq!((s, &known), (StatusCode::ACCEPTED, &unknown));
    assert_eq!(known, before);

    let mail = mails_to(&smtp, "ada@example.com", 1).await.remove(0);
    assert!(subject(&mail).contains("Reset your Orbyn Forge password"), "{mail}");
    let token = token_in(&mail, &h.base);

    // The link names the account and needs no code.
    let anon = Client::anonymous(&h.base);
    let (s, info) = anon.post("/api/v1/auth/password-reset/check", json!({ "token": token })).await;
    assert_eq!(
        (s, info["login"].as_str(), info["mfa"].as_bool()),
        (StatusCode::OK, Some("ada@example.com"), Some(false))
    );

    // A password the policy refuses leaves the link usable.
    let short = json!({ "token": token, "new_password": "short" });
    let (s, _) = anon.post("/api/v1/auth/password-reset/confirm", short).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let good = json!({ "token": token, "new_password": NEW_PASSWORD });
    let (s, e) = anon.post("/api/v1/auth/password-reset/confirm", good.clone()).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");

    // The old session is gone, the new password works, the link is used up.
    let (s, _) = ada.get("/api/v1/me").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    Client::login(&h.base, "ada@example.com", NEW_PASSWORD).await;
    let (s, e) = anon.post("/api/v1/auth/password-reset/confirm", good).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::BAD_REQUEST, Some("invalid_grant")), "{e}");

    // A notice follows; neither it nor the audit log carries the token.
    let mails = mails_to(&smtp, "ada@example.com", 2).await;
    assert!(subject(&mails[1]).contains("password was changed"), "{}", mails[1]);
    let (text, html) = text_and_html(&mails[1]);
    assert!(!text.contains(&token) && !html.contains(&token), "the notice never holds the token");
    let (_, audit) = admin.get("/api/v1/audit?limit=200").await;
    let text = audit.to_string();
    assert!(text.contains("auth.password.reset_requested") && text.contains("auth.password.reset\""), "{text}");
    assert!(!text.contains(&token));
    h.app.stop().await;
}

#[tokio::test]
async fn an_account_with_an_authenticator_needs_its_code() {
    use forge_identity::totp;

    let h = start_lab().await;
    let state = &h.app.state;
    let (_admin, smtp) = with_system_email(&h).await;
    let grace = state.identity.create_account(None, Some("grace@example.com"), "Grace", PASSWORD).await.unwrap();
    let (secret_b32, _) = state.identity.new_totp_secret(&grace);
    let secret = totp::base32_decode(&secret_b32).unwrap();
    let now = || {
        i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()).unwrap()
    };
    let code = || format!("{:06}", totp::code_at(&secret, now()));

    // A code works once (#40): enroll with the previous code, still inside
    // the allowed drift, so the current one is free for the step-up.
    crate::common::clear_of_step_boundary().await;
    let previous = format!("{:06}", totp::code_at(&secret, now() - 30));
    state.identity.confirm_totp(grace.id, &secret_b32, &previous).await.unwrap();

    let (s, _) = forgot(&h, "grace@example.com").await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let token = token_in(&mails_to(&smtp, "grace@example.com", 1).await[0], &h.base);
    let anon = Client::anonymous(&h.base);
    let (_, info) = anon.post("/api/v1/auth/password-reset/check", json!({ "token": token })).await;
    assert_eq!(info["mfa"], true, "{info}");

    // The mailbox alone is not enough.
    let (s, e) =
        anon.post("/api/v1/auth/password-reset/confirm", json!({ "token": token, "new_password": NEW_PASSWORD })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::UNAUTHORIZED, Some("mfa_required")), "{e}");
    let wrong = json!({ "token": token, "new_password": NEW_PASSWORD, "totp": "000000" });
    let (s, e) = anon.post("/api/v1/auth/password-reset/confirm", wrong).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::UNAUTHORIZED, Some("invalid_mfa")), "{e}");

    let right = json!({ "token": token, "new_password": NEW_PASSWORD, "totp": code() });
    let (s, e) = anon.post("/api/v1/auth/password-reset/confirm", right).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "{e}");
    let user = state.store.get_user(grace.id).await.unwrap();
    assert!(forge_identity::password::verify(NEW_PASSWORD, user.password_hash.as_deref().unwrap()));
    h.app.stop().await;
}

#[tokio::test]
async fn root_on_the_server_host_resets_a_password_and_signs_the_user_out() {
    let h = start_lab().await;
    let admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    let r = forge_server::bootstrap::local_reset_password(&h.app.state, ADMIN_EMAIL, NEW_PASSWORD, true).await.unwrap();
    assert_eq!(r.api_keys_revoked, Some(0));
    assert!(!r.disabled && !r.had_no_password);

    let (s, _) = admin.get("/api/v1/me").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "old sessions are signed out");
    let admin = Client::login(&h.base, ADMIN_EMAIL, NEW_PASSWORD).await;
    let (_, audit) = admin.get("/api/v1/audit?limit=50").await;
    let text = audit.to_string();
    assert!(text.contains("forge-server reset-password") && text.contains("system:forge"), "{text}");

    // The policy applies, and unknown users are reported.
    let short = forge_server::bootstrap::local_reset_password(&h.app.state, ADMIN_EMAIL, "short", false).await;
    assert!(short.is_err());
    let none = forge_server::bootstrap::local_reset_password(&h.app.state, "nobody", NEW_PASSWORD, false).await;
    assert!(none.unwrap_err().to_string().contains("no user"));
    h.app.stop().await;
}

/// The SMTP password is write-only, kept only for the same server and
/// user, and never sent without TLS.
#[tokio::test]
async fn the_system_email_password_is_write_only() {
    const SMTP_PASSWORD: &str = "Sm7p-system-pa55word";

    let h = start_lab().await;
    let mut admin = Client::login(&h.base, ADMIN_EMAIL, PASSWORD).await;
    step_up(&mut admin).await;
    let mut body = json!({
        "smtp_host": "smtp.example.com",
        "tls": "starttls",
        "username": "forge",
        "password": SMTP_PASSWORD,
        "from": "forge@example.com",
    });
    let (s, v) = admin.put("/api/v1/server/system-email", body.clone()).await;
    assert_eq!(
        (s, v["smtp_port"].as_u64(), v["password_set"].as_bool()),
        (StatusCode::OK, Some(587), Some(true)),
        "{v}"
    );

    // Kept for the same server and user, required when the host changes.
    body.as_object_mut().unwrap().remove("password");
    let (s, v) = admin.put("/api/v1/server/system-email", body.clone()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    body["smtp_host"] = json!("smtp2.example.com");
    let (s, _) = admin.put("/api/v1/server/system-email", body.clone()).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // A user name over an unencrypted connection is refused.
    body["tls"] = json!("none");
    body["password"] = json!(SMTP_PASSWORD);
    let (s, _) = admin.put("/api/v1/server/system-email", body).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Never in an answer, the settings list or the audit log.
    for path in ["/api/v1/server/settings", "/api/v1/settings", "/api/v1/audit?limit=100"] {
        let (_, v) = admin.get(path).await;
        assert!(!v.to_string().contains(SMTP_PASSWORD), "{path}: {v}");
    }

    let (_, settings) = admin.get("/api/v1/server/settings").await;
    assert_eq!(settings["system_email"]["smtp_host"], "smtp.example.com", "{settings}");

    // Only platform administrators see or change it.
    let auditor = user_with_role(&h, &admin, "aud@example.com", "auditor", "platform:root").await;
    let (s, v) = auditor.get("/api/v1/server/settings").await;
    assert_eq!((s, &v["system_email"]), (StatusCode::OK, &Value::Null), "{v}");
    let (s, _) = auditor
        .put("/api/v1/server/system-email", json!({ "smtp_host": "x.example.com", "from": "a@example.com" }))
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, v) = admin.call(reqwest::Method::DELETE, "/api/v1/server/system-email", None).await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("not_set")));
    h.app.stop().await;
}

#[tokio::test]
async fn test_messages_are_limited_per_person() {
    let h = start_lab().await;
    let (admin, smtp) = with_system_email(&h).await;
    let test = "/api/v1/server/system-email/test";

    // Five a minute are sent...
    for _ in 0..5 {
        let (s, t) = admin.post(test, json!({})).await;
        assert_eq!((s, t["sent"].as_bool()), (StatusCode::OK, Some(true)), "{t}");
    }

    // ...the sixth is refused before anything is sent, whoever it is to.
    let (s, e) = admin.post(test, json!({ "to": "other@example.com" })).await;
    assert_eq!((s, e["title"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("throttled")), "{e}");
    assert_eq!(smtp.mails().len(), 5, "the refused test reached no server");

    // The limit is per person: another administrator still sends one.
    let mut ops = user_with_role(&h, &admin, "ops@example.com", "platform_admin", "platform:root").await;
    step_up(&mut ops).await;
    let (s, t) = ops.post(test, json!({})).await;
    assert_eq!((s, t["sent"].as_bool()), (StatusCode::OK, Some(true)), "{t}");

    // And it is apart from reset links: the limited person still gets one.
    let (s, _) = forgot(&h, ADMIN_EMAIL).await;
    assert_eq!(s, StatusCode::ACCEPTED);
    let mails = mails_to(&smtp, ADMIN_EMAIL, 6).await;
    assert!(mails.iter().any(|m| text_and_html(m).0.contains("/reset-password#token=")), "no reset link sent");

    // Someone who may not use the system email is refused as such every
    // time: the limit is counted after the access checks.
    let viewer = user_with_role(&h, &admin, "viewer@example.com", "auditor", "platform:root").await;

    for _ in 0..6 {
        assert_eq!(viewer.post(test, json!({})).await.0, StatusCode::FORBIDDEN);
    }

    h.app.stop().await;
}

#[tokio::test]
async fn refused_test_messages_count_towards_the_limit() {
    let h = start_lab().await;
    let (admin, smtp) = with_system_email_replying(&h, 550).await;
    let test = "/api/v1/server/system-email/test";

    // Five attempts the server refuses still count...
    for _ in 0..5 {
        let (s, t) = admin.post(test, json!({})).await;
        assert_eq!((s, t["sent"].as_bool(), t["smtp_reply"].as_u64()), (StatusCode::OK, Some(false), Some(550)), "{t}");
    }

    // ...so the sixth does not reach the server.
    assert_eq!(admin.post(test, json!({})).await.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(smtp.mails().len(), 5);

    h.app.stop().await;
}

#[tokio::test]
async fn a_tripped_test_limit_is_audited_once() {
    let h = start_lab().await;
    let (admin, _smtp) = with_system_email(&h).await;
    let test = "/api/v1/server/system-email/test";

    for _ in 0..5 {
        assert_eq!(admin.post(test, json!({})).await.0, StatusCode::OK);
    }

    for _ in 0..3 {
        assert_eq!(admin.post(test, json!({})).await.0, StatusCode::TOO_MANY_REQUESTS);
    }

    let (_, audit) = admin.get("/api/v1/audit?action=server.system_email.test&limit=100").await;
    let throttled: Vec<_> = audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["outcome"] == "denied" && e["details"]["reason"] == "too many test messages")
        .collect();
    assert_eq!(throttled.len(), 1, "{audit}");
    assert_eq!(throttled[0]["details"].as_object().unwrap().len(), 1, "only the reason: {}", throttled[0]);

    h.app.stop().await;
}
