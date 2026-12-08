//! The `Api` client: its auth modes, payloads and constructors.

use std::time::Duration;

use reqwest::Method;
use serde_json::Value;

use super::{http_client, now_ms};
use crate::creds::Tokens;
use crate::error::{CliError, Result};

/// OAuth public client registered in Forge (`forge-identity` defaults).
pub const CLIENT_ID: &str = "forge-app";

#[derive(Debug, Clone)]
pub(super) enum Payload<'a> {
    None,
    Json(&'a Value),
    Bytes(Vec<u8>),
    /// A local file, streamed with its length (opened again for each attempt).
    File {
        path: &'a std::path::Path,
        len: u64,
        content_type: &'a str,
    },
}

#[derive(Debug)]
pub(super) enum Auth {
    None,
    /// `FORGE_TOKEN`: used as-is, never refreshed or stored.
    Static(String),
    /// A context login (refreshable, stored).
    Context {
        name: String,
        tokens: Tokens,
    },
}

#[derive(Debug)]
pub struct Api {
    pub(super) http: reqwest::Client,
    pub server: String,
    pub(super) auth: Auth,
    /// May prompt for a one-time code when an action needs MFA (a terminal,
    /// and not `--non-interactive`).
    pub(super) interactive: bool,
    /// `--idempotency-key` for the next mutation, instead of a random one.
    pub(super) idempotency_key: Option<String>,
    /// Total time allowed per request instead of the client's default
    /// (object transfers take longer than an API call).
    pub(super) request_timeout: Option<Duration>,
}

impl Api {
    pub fn anonymous(server: String, ca_file: Option<&str>) -> Result<Self> {
        Self::new(server, ca_file, Auth::None)
    }

    pub fn with_token(server: String, ca_file: Option<&str>, token: String) -> Result<Self> {
        Self::new(server, ca_file, Auth::Static(token))
    }

    pub fn with_context(server: String, ca_file: Option<&str>, name: String, tokens: Tokens) -> Result<Self> {
        Self::new(server, ca_file, Auth::Context { name, tokens })
    }

    fn new(server: String, ca_file: Option<&str>, auth: Auth) -> Result<Self> {
        Ok(Self {
            http: http_client(ca_file)?,
            server,
            auth,
            interactive: false,
            idempotency_key: None,
            request_timeout: None,
        })
    }

    /// Total time each following request may take (`None`: the client's
    /// five minutes). Object uploads and downloads set a longer one.
    pub fn set_request_timeout(&mut self, timeout: Option<Duration>) {
        self.request_timeout = timeout;
    }

    /// Like [`Api::send`] with a local file as the body, streamed from disk
    /// with its `Content-Length` (never read into memory).
    pub async fn send_file(
        &mut self,
        method: Method,
        path: &str,
        file: &std::path::Path,
        content_type: &str,
    ) -> Result<reqwest::Response> {
        let len =
            tokio::fs::metadata(file).await.map_err(|e| CliError::usage(format!("{}: {e}", file.display())))?.len();
        self.send_payload(method, path, Payload::File { path: file, len, content_type }).await
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Lets the client ask for a one-time code when an action needs MFA.
    pub fn set_interactive(&mut self, interactive: bool) {
        self.interactive = interactive;
    }

    /// The bearer token for a WebSocket (sent in the `Authorization` header,
    /// never the URL), refreshed first when it expires within two minutes.
    pub async fn access_token(&mut self) -> Result<Option<String>> {
        if let Auth::Context { tokens, .. } = &self.auth
            && tokens.expires_at_ms <= now_ms() + 120_000
        {
            self.refresh().await?;
        }
        Ok(self.bearer().map(str::to_owned))
    }

    /// Uses `key` as the `Idempotency-Key` of the next mutation.
    pub fn set_idempotency_key(&mut self, key: Option<String>) {
        self.idempotency_key = key;
    }
}
