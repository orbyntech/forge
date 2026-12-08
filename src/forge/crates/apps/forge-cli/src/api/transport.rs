//! HTTP transport helpers: the client, retries, backoff, one-time codes and problem errors.

use std::time::Duration;

use reqwest::Method;
use serde_json::Value;

use crate::error::{CliError, Exit, Result};

/// Retries of a mutation after a transport error, a 502/503/504/429 or
/// `idempotency_in_progress` (same key each time).
pub(super) const MUTATION_RETRIES: u32 = 3;

pub(super) fn is_mutation(m: &Method) -> bool {
    matches!(*m, Method::POST | Method::PUT | Method::PATCH | Method::DELETE)
}

/// A random key for one mutation: 128 bits, hex.
pub fn new_idempotency_key() -> Result<String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut b = [0u8; 16];
    SystemRandom::new().fill(&mut b).map_err(|_| CliError::new(Exit::General, "no secure random source"))?;

    Ok(hex::encode(b))
}

/// Exponential backoff with jitter, or the server's `Retry-After` (capped).
pub(super) fn backoff(attempt: u32, retry_after: Option<u64>) -> Duration {
    use ring::rand::{SecureRandom, SystemRandom};

    if let Some(s) = retry_after {
        return Duration::from_secs(s.min(30));
    }

    let base = 250u64 << attempt.min(5);
    let mut j = [0u8; 2];
    let _ = SystemRandom::new().fill(&mut j);

    Duration::from_millis(base + u64::from(u16::from_le_bytes(j)) % base)
}

/// Asks for a one-time code on the terminal (step-up).
pub fn prompt_code(non_interactive: bool) -> Result<String> {
    use std::io::{BufRead, IsTerminal, Write};

    if non_interactive || !std::io::stdin().is_terminal() {
        return Err(CliError::new(Exit::MfaRequired, "pass the code with --code (no terminal to ask on)")
            .with_code("step_up_required"));
    }

    crate::errp!("One-time code from your authenticator app: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let code: String = line.chars().filter(char::is_ascii_digit).collect();
    if code.len() != 6 {
        return Err(CliError::usage("a one-time code has 6 digits"));
    }

    Ok(code)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

pub fn http_client(ca_file: Option<&str>) -> Result<reqwest::Client> {
    let mut b = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("forge-cli/", env!("CARGO_PKG_VERSION")));

    if let Some(path) = ca_file {
        let pem = std::fs::read(path).map_err(|e| CliError::usage(format!("CA file {path}: {e}")))?;
        let certs =
            reqwest::Certificate::from_pem_bundle(&pem).map_err(|e| CliError::usage(format!("CA file {path}: {e}")))?;

        for c in certs {
            b = b.add_root_certificate(c);
        }
    }

    b.build().map_err(|e| CliError::new(Exit::Transport, e.to_string()))
}

pub(super) fn transport(e: &reqwest::Error) -> CliError {
    let exit = if e.is_timeout() { Exit::Timeout } else { Exit::Transport };
    let mut msg = e.to_string();
    let mut src = std::error::Error::source(e);

    while let Some(s) = src {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        src = s.source();
    }

    let mut err = CliError::new(exit, msg);
    err.retryable = true;

    err
}

/// Turns a non-success response into a typed error (RFC 9457 problem body).
pub async fn problem(resp: reqwest::Response) -> CliError {
    let status = resp.status().as_u16();
    let request_id = resp.headers().get("x-request-id").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let body = resp.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let title = v.get("title").and_then(Value::as_str).or_else(|| v.get("error").and_then(Value::as_str));
    let detail = v
        .get("detail")
        .and_then(Value::as_str)
        .or_else(|| v.get("message").and_then(Value::as_str))
        .or_else(|| v.get("error_description").and_then(Value::as_str));
    let detail = detail.map(str::to_owned).or_else(|| (!body.is_empty() && body.len() < 300).then(|| body.clone()));

    CliError::from_http(status, title, detail.as_deref(), request_id)
}
