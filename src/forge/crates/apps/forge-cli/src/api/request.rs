//! Sending requests: idempotency keys, step-up and retries with backoff.

use reqwest::{Method, StatusCode};
use serde::Serialize;
use serde_json::Value;

use super::{
    Api, Auth, MUTATION_RETRIES, Payload, backoff, is_mutation, new_idempotency_key, now_ms, problem, prompt_code,
    transport,
};
use crate::error::{CliError, Exit, Result};

impl Api {
    /// Sends a request with auth and one refresh-and-retry on 401; returns
    /// the successful response (errors become typed `CliError`s).
    pub async fn send(&mut self, method: Method, path: &str, body: Option<&Value>) -> Result<reqwest::Response> {
        self.send_payload(method, path, body.map_or(Payload::None, Payload::Json)).await
    }

    /// Like [`Api::send`] with raw bytes (`application/octet-stream`).
    pub async fn send_bytes(&mut self, method: Method, path: &str, bytes: Vec<u8>) -> Result<reqwest::Response> {
        self.send_payload(method, path, Payload::Bytes(bytes)).await
    }

    /// [`Api::send_with_step_up`] with an `Idempotency-Key` on mutations,
    /// retried with the same key after transient failures.
    pub(super) async fn send_payload(
        &mut self,
        method: Method,
        path: &str,
        body: Payload<'_>,
    ) -> Result<reqwest::Response> {
        if !is_mutation(&method) {
            return self.send_with_step_up(method, path, body, None).await;
        }

        let key = match self.idempotency_key.take() {
            Some(k) => k,
            None => new_idempotency_key()?,
        };

        let mut attempt = 0;

        loop {
            match self.send_with_step_up(method.clone(), path, body.clone(), Some(&key)).await {
                Err(e) if e.retryable && attempt < MUTATION_RETRIES => {
                    attempt += 1;
                    crate::errln!("forge: {method} {path}: {} — retrying ({attempt}/{MUTATION_RETRIES})", e.message);
                    tokio::time::sleep(backoff(attempt, e.retry_after)).await;
                }
                r => return r,
            }
        }
    }

    /// [`Api::send_payload_once`], and once more after a step-up when the
    /// action needs MFA and a terminal can ask for the code.
    async fn send_with_step_up(
        &mut self,
        method: Method,
        path: &str,
        body: Payload<'_>,
        key: Option<&str>,
    ) -> Result<reqwest::Response> {
        match self.send_payload_once(method.clone(), path, body.clone(), key).await {
            // A FORGE_TOKEN cannot be stepped up here: the server would
            // revoke it and hand back a pair this process cannot keep.
            Err(mut e)
                if e.exit == Exit::MfaRequired
                    && e.code == "step_up_required"
                    && matches!(self.auth, Auth::Static(_)) =>
            {
                e.message = format!(
                    "{} — this needs an MFA-verified session, and a token is never stepped up. Use an elevated token \
                     (`forge api-keys create --elevated` or `forge service-accounts token-create --elevated`), or sign in \
                     with a context and run `forge auth step-up`. Set up MFA in Profile → Password & security (/profile/security)",
                    e.message
                );
                Err(e)
            }
            Err(e)
                if e.exit == Exit::MfaRequired
                    && e.code == "step_up_required"
                    && self.interactive
                    && path != "/api/v1/auth/step-up" =>
            {
                crate::errln!(
                    "This action needs multi-factor authentication ({}). With a passkey instead of a code, press \
                     Ctrl-C and run `forge auth step-up --browser`.",
                    e.message
                );
                let code = prompt_code(false).map_err(|_| e)?;
                self.step_up(&code).await?;
                self.send_payload_once(method, path, body, key).await
            }
            r => r,
        }
    }

    pub(super) async fn send_payload_once(
        &mut self,
        method: Method,
        path: &str,
        body: Payload<'_>,
        key: Option<&str>,
    ) -> Result<reqwest::Response> {
        if let Auth::Context { tokens, .. } = &self.auth
            && tokens.expires_at_ms <= now_ms() + 60_000
        {
            self.refresh().await?;
        }
        let mut retried = false;

        loop {
            let mut req = self.http.request(method.clone(), format!("{}{path}", self.server));

            if let Some(t) = self.bearer() {
                req = req.bearer_auth(t);
            }

            if let Some(k) = key {
                req = req.header("Idempotency-Key", k);
            }

            if let Some(t) = self.request_timeout {
                req = req.timeout(t);
            }

            match &body {
                Payload::None => {}
                Payload::Json(b) => req = req.json(b),
                Payload::Bytes(b) => {
                    req = req.header(reqwest::header::CONTENT_TYPE, "application/octet-stream").body(b.clone());
                }
                Payload::File { path, len, content_type } => {
                    let f = tokio::fs::File::open(path)
                        .await
                        .map_err(|e| CliError::usage(format!("{}: {e}", path.display())))?;
                    req = req
                        .header(reqwest::header::CONTENT_TYPE, *content_type)
                        .header(reqwest::header::CONTENT_LENGTH, *len)
                        .body(reqwest::Body::from(f));
                }
            }

            let resp = req.send().await.map_err(|e| transport(&e))?;
            let status = resp.status();
            if status == StatusCode::UNAUTHORIZED && !retried && matches!(self.auth, Auth::Context { .. }) {
                retried = true;
                self.refresh().await?;

                continue;
            }

            if status.is_redirection() {
                return Err(CliError::new(
                    Exit::Transport,
                    format!("unexpected redirect from {path} (redirects are not followed)"),
                ));
            }

            if !status.is_success() {
                let retry_after = resp
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.trim().parse::<u64>().ok());
                let mut e = problem(resp).await;
                e.retry_after = retry_after;

                return Err(e);
            }

            return Ok(resp);
        }
    }

    /// Sends a request; JSON in, JSON out. 204 → `Value::Null`.
    pub async fn call(&mut self, method: Method, path: &str, body: Option<&Value>) -> Result<Value> {
        let resp = self.send(method, path, body).await?;
        if resp.status() == StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }

        let text = resp.text().await.map_err(|e| transport(&e))?;

        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    pub async fn get(&mut self, path: &str) -> Result<Value> {
        self.call(Method::GET, path, None).await
    }

    pub async fn post(&mut self, path: &str, body: &Value) -> Result<Value> {
        self.call(Method::POST, path, Some(body)).await
    }

    /// [`Api::call`] with a typed body, serialised with `serde_json::to_value`
    /// so the request matches one built by hand.
    pub async fn send_json<B: Serialize + ?Sized>(&mut self, method: Method, path: &str, body: &B) -> Result<Value> {
        let body = serde_json::to_value(body)?;

        self.call(method, path, Some(&body)).await
    }

    /// POSTs a typed body ([`Api::send_json`]).
    pub async fn post_json<B: Serialize + ?Sized>(&mut self, path: &str, body: &B) -> Result<Value> {
        self.send_json(Method::POST, path, body).await
    }

    /// PUTs a typed body ([`Api::send_json`]).
    pub async fn put_json<B: Serialize + ?Sized>(&mut self, path: &str, body: &B) -> Result<Value> {
        self.send_json(Method::PUT, path, body).await
    }

    /// Revokes the session server-side (best effort; reports the outcome).
    pub async fn logout(&mut self) -> Result<()> {
        self.call(Method::POST, "/api/v1/auth/logout", None).await.map(|_| ())
    }
}
