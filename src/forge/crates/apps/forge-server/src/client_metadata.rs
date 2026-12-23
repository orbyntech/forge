//! Reads OAuth Client ID Metadata Documents (CIMD) for MCP connectors
//! (D-293). A connector such as ChatGPT names itself by a URL; Forge reads
//! the JSON document there to learn its name and redirect URIs.
//!
//! The URL comes from an untrusted authorization request, so the fetch is
//! treated as server-side request forgery input: it uses the alert
//! transport's address rules (no loopback, private, link-local, metadata or
//! reserved addresses, checked on every resolved address), follows no
//! redirect, uses no proxy, verifies TLS, and bounds time and size.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_alerts::notify::target::{TargetRules, check_address};
use forge_core::ports::ClientMetadataSource;
use forge_core::{DomainError, DomainResult};
use serde_json::Value;

use forge_alerts::notifying::GuardedResolver;

/// Largest metadata document read.
pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024;
/// Time to connect to the document's host.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Time for the whole fetch.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Fetches metadata documents over HTTPS.
#[derive(Debug, Clone)]
pub struct HttpClientMetadata {
    client: reqwest::Client,
    rules: TargetRules,
}

impl HttpClientMetadata {
    /// `local` also allows `http`, private and loopback addresses: labs and
    /// tests only (`[mcp] metadata_allow_local`).
    pub fn new(local: bool) -> Result<Self, reqwest::Error> {
        let rules = TargetRules { allow_http: local, allow_private: local, allow_loopback: local };
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            // A redirect could lead to an address the rules refuse.
            .redirect(reqwest::redirect::Policy::none())
            // A proxy would resolve the name itself, past the address rules.
            .no_proxy()
            .dns_resolver(Arc::new(GuardedResolver { rules }))
            .user_agent(concat!("Orbyn-Forge/", env!("CARGO_PKG_VERSION")))
            .build()?;

        Ok(Self { client, rules })
    }
}

fn refused(m: &str) -> DomainError {
    DomainError::Invalid(m.to_owned())
}

/// Whether a `Content-Type` names JSON.
fn is_json(content_type: Option<&str>) -> bool {
    content_type
        .map(|v| v.split(';').next().unwrap_or_default().trim().to_ascii_lowercase())
        .is_some_and(|m| m == "application/json" || m.ends_with("+json"))
}

#[async_trait]
impl ClientMetadataSource for HttpClientMetadata {
    async fn fetch(&self, url: &str) -> DomainResult<Value> {
        let u = url::Url::parse(url).map_err(|_| refused("the client_id is not a URL"))?;

        // The resolver is not asked about a literal address: check it here.
        let literal = match u.host() {
            Some(url::Host::Ipv4(a)) => Some(IpAddr::V4(a)),
            Some(url::Host::Ipv6(a)) => Some(IpAddr::V6(a)),
            Some(url::Host::Domain(_)) => None,
            None => return Err(refused("the client_id has no host")),
        };

        let blocked = literal.is_some_and(|ip| check_address(ip, self.rules).is_err());

        if blocked || (u.scheme() != "https" && !self.rules.allow_http) {
            return Err(refused("the document's address is not allowed"));
        }

        // Errors never quote reqwest's text: it can name resolved addresses.
        let mut resp = self
            .client
            .get(u)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|_| refused("the document could not be fetched"))?;

        if resp.status() != reqwest::StatusCode::OK {
            return Err(refused(&format!("the document's address answered {}", resp.status().as_u16())));
        }

        let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok());

        if !is_json(content_type) {
            return Err(refused("the document is not application/json"));
        }

        if resp.content_length().is_some_and(|n| n > MAX_DOCUMENT_BYTES as u64) {
            return Err(refused("the document is larger than 64 KiB"));
        }

        // Read in chunks so a server that lies about its length is cut off.
        let mut body = Vec::new();

        while let Some(chunk) = resp.chunk().await.map_err(|_| refused("the document could not be read"))? {
            if body.len() + chunk.len() > MAX_DOCUMENT_BYTES {
                return Err(refused("the document is larger than 64 KiB"));
            }

            body.extend_from_slice(&chunk);
        }

        let doc: Value = serde_json::from_slice(&body).map_err(|_| refused("the document is not valid JSON"))?;

        if !doc.is_object() {
            return Err(refused("the document is not a JSON object"));
        }

        Ok(doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_json_is_read() {
        assert!(is_json(Some("application/json")));
        assert!(is_json(Some("Application/JSON; charset=utf-8")));
        assert!(is_json(Some("application/oauth-client+json")));
        assert!(!is_json(Some("text/html")));
        assert!(!is_json(None));
    }

    #[tokio::test]
    async fn internal_addresses_are_refused_before_any_connection() {
        let strict = HttpClientMetadata::new(false).unwrap_or_else(|e| panic!("{e}"));

        for url in [
            "https://127.0.0.1/client.json",
            "https://10.0.0.1/client.json",
            "https://169.254.169.254/latest/meta-data",
            "https://[::1]/client.json",
            "https://[::ffff:127.0.0.1]/client.json",
            "http://example.com/client.json",
            "https://localhost/client.json",
        ] {
            assert!(strict.fetch(url).await.is_err(), "{url}");
        }
    }
}
