//! Step-up, bearer tokens, token refresh under the lock and token parsing.

use reqwest::Method;
use serde_json::Value;

use super::{Api, Auth, Payload, now_ms, problem, transport};
use crate::creds::{self, Tokens};
use crate::ctx::{Lock, config_dir};
use crate::error::{CliError, Result};

impl Api {
    /// Verifies a one-time code for this session (RFC 9470 step-up). The
    /// server answers a bearer session with a new token pair that carries
    /// MFA; it replaces the stored one.
    pub async fn step_up(&mut self, code: &str) -> Result<Value> {
        if matches!(self.auth, Auth::Static(_)) {
            // The server revokes the stepped-up session and answers with a new
            // pair; a one-shot FORGE_TOKEN would silently stop working.
            return Err(CliError::usage(
                "FORGE_TOKEN cannot be stepped up: sign in with a context (`forge auth login`), then run `forge auth step-up`",
            )
            .with_code("step_up_needs_context"));
        }

        let resp = self
            .send_payload_once(
                Method::POST,
                "/api/v1/auth/step-up",
                Payload::Json(&serde_json::json!({ "code": code })),
                None,
            )
            .await?;
        let v: Value = resp.json().await.map_err(|e| transport(&e))?;
        if v.get("access_token").is_some() {
            let fresh = token_pair(&self.server, &v)?;

            match &mut self.auth {
                Auth::Context { name, tokens } => {
                    let dir = config_dir()?;
                    let _lock = Lock::acquire(&dir)?;
                    creds::save(name, &fresh)?;
                    *tokens = fresh;
                }
                // Refused above: a FORGE_TOKEN is never stepped up.
                Auth::Static(_) | Auth::None => {}
            }
        }

        Ok(serde_json::json!({ "mfa": true }))
    }

    pub(super) fn bearer(&self) -> Option<&str> {
        match &self.auth {
            Auth::None => None,
            Auth::Static(t) => Some(t),
            Auth::Context { tokens, .. } => Some(&tokens.access_token),
        }
    }

    /// Refreshes the access token (rotating the refresh token) under the lock.
    pub(super) async fn refresh(&mut self) -> Result<()> {
        let Auth::Context { name, tokens } = &mut self.auth else {
            return Err(CliError::auth("the token was rejected; sign in again or supply a new FORGE_TOKEN"));
        };

        let dir = config_dir()?;
        let _lock = Lock::acquire(&dir)?;

        // Another process may have refreshed while we waited for the lock.
        if let Some(stored) = creds::for_server(name, &self.server)?
            && stored.refresh_token != tokens.refresh_token
            && stored.expires_at_ms > now_ms() + 60_000
        {
            *tokens = stored;
            return Ok(());
        }

        let resp = self
            .http
            .post(format!("{}/oauth/token", self.server))
            .form(&[("grant_type", "refresh_token"), ("refresh_token", tokens.refresh_token.as_str())])
            .send()
            .await
            .map_err(|e| transport(&e))?;

        if !resp.status().is_success() {
            let e = problem(resp).await;
            return Err(CliError::auth(format!(
                "your session expired ({}); run `forge auth login --context {name}`",
                e.message
            )));
        }

        let v: Value = resp.json().await.map_err(|e| transport(&e))?;
        let fresh = token_pair(&self.server, &v)?;
        creds::save(name, &fresh)?;
        *tokens = fresh;

        Ok(())
    }
}

/// Parses an OAuth token response into stored tokens.
pub fn token_pair(server: &str, v: &Value) -> Result<Tokens> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let access_token = s("access_token").ok_or_else(|| CliError::auth("token response without access_token"))?;
    let refresh_token = s("refresh_token").ok_or_else(|| CliError::auth("token response without refresh_token"))?;
    let expires_in = v.get("expires_in").and_then(Value::as_i64).unwrap_or(3600);

    Ok(Tokens { server: server.to_owned(), access_token, refresh_token, expires_at_ms: now_ms() + expires_in * 1000 })
}
