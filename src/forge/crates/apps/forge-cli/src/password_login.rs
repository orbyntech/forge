//! Headless password sign-in for scripts and first-run setup:
//! `forge auth login --username <u> --password-stdin`.
//!
//! 1. `GET /api/v1/auth/challenge?login=<u>`: the login proof of work
//!    (D-064), solved here: a nonce so that SHA-256(salt || nonce) starts
//!    with `difficulty` zero bits.
//! 2. `POST /api/v1/auth/login` with the password (and a one-time code when
//!    the account has MFA). This gives a short-lived web session.
//! 3. That session authorizes the CLI's first-party client with PKCE
//!    (`GET /oauth/authorize`, redirect read, never followed) and the code is
//!    exchanged at `/oauth/token`: the same token pair the browser flow
//!    stores, so refresh, step-up and logout work the same.
//! 4. The web session is signed out.
//!
//! The password and code come from standard input only, never from an
//! argument or the environment, and are never printed or logged.

use std::io::BufRead;

use reqwest::header::{COOKIE, HeaderMap, LOCATION, SET_COOKIE};
use serde::Serialize;
use serde_json::Value;

use crate::api::{CLIENT_ID, http_client, problem, token_pair};
use crate::creds::Tokens;
use crate::error::{CliError, Exit, Result};

/// The redirect URI registered for the CLI's client. The server answers it
/// in a `Location` header that is read, never followed.
const REDIRECT_URI: &str = "http://127.0.0.1/callback";
/// The web session cookie the login sets.
const SESSION_COOKIE: &str = "forge_session";
/// The only proof-of-work algorithm the server hands out.
const POW_ALGORITHM: &str = "sha256-leading-zero-bits";

/// A password or one-time code: never shown by `Debug`.
pub struct Secret(String);

impl Secret {
    fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// The body of `POST /api/v1/auth/login`.
#[derive(Serialize)]
struct LoginBody<'a> {
    login: &'a str,
    password: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    totp: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    challenge_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
}

/// What to sign in with.
#[derive(Debug)]
pub struct Credentials {
    pub username: String,
    pub password: Secret,
    pub totp: Option<Secret>,
}

/// One line of `input` without its line ending; `None` at end of input.
fn read_line(input: &mut impl BufRead) -> Result<Option<String>> {
    let mut line = String::new();

    if input.read_line(&mut line)? == 0 {
        return Ok(None);
    }

    let end = line.trim_end_matches(['\r', '\n']).len();
    line.truncate(end);

    Ok(Some(line))
}

/// Reads the password (first line) and, with `totp_stdin`, the one-time
/// code (second line) from `input`. A code from `--totp` is used as given.
pub fn read_secrets(
    input: &mut impl BufRead,
    totp_stdin: bool,
    totp_arg: Option<String>,
) -> Result<(Secret, Option<Secret>)> {
    let password = read_line(input)?.filter(|p| !p.is_empty());
    let password = password.ok_or_else(|| {
        CliError::usage("no password on standard input: pipe it in, for example `--password-stdin < file`")
    })?;

    let totp = if totp_stdin {
        let code = read_line(input)?.map(|c| c.trim().to_owned()).filter(|c| !c.is_empty());
        Some(code.ok_or_else(|| CliError::usage("--totp-stdin: put the one-time code on the line after the password"))?)
    } else {
        totp_arg.map(|c| c.trim().to_owned())
    };

    if let Some(code) = &totp
        && (code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(CliError::usage("a one-time code has 6 digits"));
    }

    Ok((Secret(password), totp.map(Secret)))
}

/// A login challenge as `GET /auth/challenge` returns it.
#[derive(Debug, PartialEq, Eq)]
pub struct Challenge {
    pub id: String,
    pub salt: Vec<u8>,
    pub bits: u8,
}

/// Parses the challenge answer: `None` when the server asks for none.
pub fn parse_challenge(v: &Value) -> Result<Option<Challenge>> {
    if v.get("required").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }

    let bad =
        |m: &str| CliError::new(Exit::General, format!("the server sent a login challenge the CLI cannot solve: {m}"));
    let algorithm = v.get("algorithm").and_then(Value::as_str).unwrap_or(POW_ALGORITHM);

    if algorithm != POW_ALGORITHM {
        return Err(bad(&format!("unknown algorithm `{algorithm}`")));
    }

    let id = v.get("id").and_then(Value::as_str).ok_or_else(|| bad("no id"))?.to_owned();
    let salt = v.get("salt").and_then(Value::as_str).and_then(forge_secrets::pow::salt_from_hex);
    let salt = salt.ok_or_else(|| bad("bad salt"))?;
    let bits = v.get("difficulty").and_then(Value::as_u64).and_then(|b| u8::try_from(b).ok());
    let bits = bits.filter(|b| *b <= forge_secrets::pow::MAX_BITS).ok_or_else(|| bad("difficulty out of range"))?;

    Ok(Some(Challenge { id, salt, bits }))
}

/// Solves `c` off the async runtime (up to 2^26 hashes, a few seconds).
pub async fn solve(c: &Challenge) -> Result<String> {
    let (salt, bits) = (c.salt.clone(), c.bits);

    tokio::task::spawn_blocking(move || forge_secrets::pow::solve(&salt, bits))
        .await
        .map_err(|e| CliError::new(Exit::General, format!("solving the login challenge: {e}")))
}

/// The value of cookie `name` among the `Set-Cookie` headers.
pub fn set_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(SET_COOKIE).iter().filter_map(|v| v.to_str().ok()).find_map(|v| {
        let (k, rest) = v.split_once('=')?;
        let value = rest.split(';').next()?.trim();

        (k.trim() == name && !value.is_empty()).then(|| value.to_owned())
    })
}

/// The `code` of an authorize redirect when its `state` is ours.
pub fn code_from_redirect(location: &str, state: &str) -> Option<String> {
    let url = url::Url::parse(location).ok()?;
    let (mut code, mut got) = (None, None);

    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => got = Some(v.into_owned()),
            _ => {}
        }
    }

    if got.as_deref() != Some(state) {
        return None;
    }

    code
}

/// The error for a refused login, with what to do next.
async fn refused(resp: reqwest::Response, with_code: bool) -> CliError {
    let e = problem(resp).await;

    match e.code.as_str() {
        "mfa_required" if !with_code => CliError::new(
            Exit::MfaRequired,
            "this account needs a one-time code: pass --totp <code> or --totp-stdin, or sign in with `forge auth login` (browser) or `forge auth login --device`",
        )
        .with_code("mfa_required"),
        "passkey_required" => CliError::new(
            Exit::MfaRequired,
            "this account has a passkey, which a terminal cannot use: sign in with `forge auth login` (browser) or `forge auth login --device`",
        )
        .with_code("passkey_required"),
        "captcha_required" => CliError::auth(
            "after failed sign-ins the server asks for an image CAPTCHA, which needs a person: sign in with `forge auth login` (browser) or `--device`, or wait 15 minutes",
        )
        .with_code("captcha_required"),
        _ => e,
    }
}

/// Signs in with a password and returns tokens for `server`.
pub async fn password(server: &str, ca_file: Option<&str>, creds: &Credentials) -> Result<Tokens> {
    let http = http_client(ca_file)?;
    let transport = |e: reqwest::Error| CliError::new(Exit::Transport, e.to_string());

    // 1. The proof of work, harder for a name with recent failures.
    let resp = http
        .get(format!("{server}/api/v1/auth/challenge"))
        .query(&[("login", creds.username.as_str())])
        .send()
        .await
        .map_err(transport)?;

    if !resp.status().is_success() {
        return Err(problem(resp).await);
    }

    let v: Value = resp.json().await.map_err(transport)?;

    let (challenge_id, nonce) = match parse_challenge(&v)? {
        Some(c) => {
            let nonce = solve(&c).await?;
            (Some(c.id), Some(nonce))
        }
        None => (None, None),
    };

    // 2. The password sign-in: a web session in a cookie.
    let body = LoginBody {
        login: &creds.username,
        password: creds.password.expose(),
        totp: creds.totp.as_ref().map(Secret::expose),
        challenge_id,
        nonce,
    };
    let resp = http.post(format!("{server}/api/v1/auth/login")).json(&body).send().await.map_err(transport)?;

    if !resp.status().is_success() {
        return Err(refused(resp, creds.totp.is_some()).await);
    }

    let session = set_cookie(resp.headers(), SESSION_COOKIE)
        .ok_or_else(|| CliError::auth("the server signed in but set no session cookie"))?;
    let v: Value = resp.json().await.map_err(transport)?;
    let csrf = v.get("csrf_token").and_then(Value::as_str).map(str::to_owned);
    let cookie = format!("{SESSION_COOKIE}={session}");

    // 3. Trade the web session for the CLI's own token pair; 4. sign the web
    // session out whatever the outcome.
    let tokens = authorize(&http, server, &cookie).await;
    let mut logout = http.post(format!("{server}/api/v1/auth/logout")).header(COOKIE, &cookie);

    if let Some(csrf) = csrf {
        logout = logout.header("x-csrf-token", csrf);
    }

    let out = logout.send().await;

    if !out.is_ok_and(|r| r.status().is_success()) {
        crate::errln!("note: the temporary browser session was not signed out; it expires on its own");
    }

    tokens
}

/// `/oauth/authorize` with the web session, then `/oauth/token`.
async fn authorize(http: &reqwest::Client, server: &str, cookie: &str) -> Result<Tokens> {
    let transport = |e: reqwest::Error| CliError::new(Exit::Transport, e.to_string());
    let (verifier, challenge) = crate::login::pkce()?;
    let state = crate::login::pkce()?.0;
    let resp = http
        .get(format!("{server}/oauth/authorize"))
        .header(COOKIE, cookie)
        .query(&[
            ("response_type", "code"),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
        ])
        .send()
        .await
        .map_err(transport)?;

    if !resp.status().is_redirection() {
        return Err(problem(resp).await);
    }

    let location = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok());
    let code = location
        .and_then(|l| code_from_redirect(l, &state))
        .ok_or_else(|| CliError::auth("the server did not authorize the CLI (no code in the redirect)"))?;
    let resp = http
        .post(format!("{server}/oauth/token"))
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", verifier.as_str()),
            ("client_id", CLIENT_ID),
            ("redirect_uri", REDIRECT_URI),
        ])
        .send()
        .await
        .map_err(transport)?;

    if !resp.status().is_success() {
        return Err(problem(resp).await);
    }

    let v: Value = resp.json().await.map_err(transport)?;

    token_pair(server, &v)
}

#[cfg(test)]
mod tests;
