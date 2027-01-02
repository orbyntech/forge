//! MCP connectors on Forge's OAuth server (issue #6): dynamic client
//! registration (RFC 7591), the consent that creates an [`AgentConnection`],
//! and audience-bound codes (RFC 8707). Connector tokens are bearer sessions
//! with a `connection_id`; the API refuses them outside `/mcp`.

use std::sync::Arc;
use std::time::Duration;

use forge_core::model::{AgentConnection, AgentMode, ConnectionScope, OAuthClientRecord, OAuthCode};
use forge_core::ports::{ClientMetadataSource, ConnectorRepository};
use forge_core::{Timestamp, UserId};
use forge_secrets::crypto::{random_token, sha256_hex};
use serde_json::Value;

use crate::service::{IdentityError, IdentityService, loopback_match};

/// Redirect URIs per registered client.
pub const MAX_REDIRECT_URIS: usize = 10;
const MAX_URI_LEN: usize = 2048;
const MAX_NAME_LEN: usize = 80;
/// Schemes a redirect URI may never use.
/// Custom URI schemes of editors that run MCP clients.
const EDITOR_SCHEMES: &[&str] = &["cursor", "vscode", "vscode-insiders", "windsurf", "zed"];
const FORBIDDEN_SCHEMES: &[&str] = &["javascript", "data", "file", "vbscript", "about", "blob", "ftp", "ws", "wss"];

/// A client read from its metadata document.
#[derive(Debug, Clone, PartialEq)]
pub struct MetadataClient {
    pub client: OAuthClientRecord,
    /// It is new here, or its document changed its name or redirect URIs.
    pub changed: bool,
}

/// What a person grants a connector on the consent page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub mode: AgentMode,
    /// `None`: everything the person can reach (D-365).
    pub scope: Option<ConnectionScope>,
}

impl IdentityService {
    /// Enables connectors (dynamic registration and consent).
    #[must_use]
    pub fn with_connectors(mut self, repo: Arc<dyn ConnectorRepository>, enabled: bool) -> Self {
        self.connectors = Some(repo);
        self.connectors_enabled = enabled;

        self
    }

    pub(crate) fn connector_repo(&self) -> Result<&Arc<dyn ConnectorRepository>, IdentityError> {
        self.connectors.as_ref().ok_or_else(|| IdentityError::InvalidRequest("connectors are not enabled".into()))
    }

    /// Lets connectors name themselves by a metadata document URL (CIMD).
    /// `insecure` allows `http` document URLs: labs and tests only.
    #[must_use]
    pub fn with_client_metadata(mut self, source: Arc<dyn ClientMetadataSource>, insecure: bool) -> Self {
        self.client_metadata = Some(source);
        self.client_metadata_insecure = insecure;

        self
    }

    /// Whether metadata document client ids are accepted.
    #[must_use]
    pub fn supports_client_metadata(&self) -> bool {
        self.client_metadata.is_some()
    }

    /// Reads the metadata document of a URL `client_id` (CIMD) and records
    /// the client, so the rest of the flow treats it like a registered one.
    /// The document is read again on every authorization request: there is
    /// no stale copy to fall back to, and a fetch that fails refuses the
    /// sign-in. `hourly_cap` limits new clients of this kind, apart from
    /// registered ones, and is checked before anything is fetched.
    pub async fn resolve_metadata_client(
        &self,
        client_id: &str,
        hourly_cap: u64,
    ) -> Result<MetadataClient, IdentityError> {
        let repo = self.connector_repo()?;
        let source = self
            .client_metadata
            .as_ref()
            .ok_or_else(|| IdentityError::InvalidRequest("client metadata documents are not accepted".into()))?;
        check_metadata_url(client_id, self.client_metadata_insecure)?;

        let known = repo.get_client(client_id).await?;

        if known.as_ref().is_some_and(|c| c.revoked_at.is_some()) {
            return Err(IdentityError::InvalidRequest("unknown client_id".into()));
        }

        let now = self.clock.now();

        if known.is_none() && repo.count_clients_since(Timestamp(now.0 - 3_600_000), true).await? >= hourly_cap {
            return Err(IdentityError::Throttled);
        }

        let doc = source.fetch(client_id).await.map_err(|e| {
            IdentityError::InvalidRequest(format!("could not read the client's metadata document: {e}"))
        })?;
        let (name, redirect_uris) = parse_metadata_document(client_id, &doc)?;

        // Nothing to store or to record when the document says what it said.
        if let Some(client) = known.as_ref().filter(|c| c.name == name && c.redirect_uris == redirect_uris) {
            return Ok(MetadataClient { client: client.clone(), changed: false });
        }

        let record = OAuthClientRecord {
            client_id: client_id.to_owned(),
            name,
            redirect_uris,
            created_at: now,
            created_ip: None,
            revoked_at: None,
            last_used_at: None,
        };
        repo.save_metadata_client(&record).await?;

        // Read back: a revocation that raced with this request still holds.
        let client = self.connector_client(client_id).await?;

        Ok(MetadataClient { client, changed: true })
    }

    /// RFC 7591 registration of a public client. `hourly_cap` limits how
    /// many clients anyone may register per hour (the endpoint is anonymous).
    pub async fn register_client(
        &self,
        name: &str,
        redirect_uris: &[String],
        created_ip: Option<String>,
        hourly_cap: u64,
    ) -> Result<OAuthClientRecord, IdentityError> {
        let repo = self.connector_repo()?;
        let name = clean_name(name)?;

        if redirect_uris.is_empty() || redirect_uris.len() > MAX_REDIRECT_URIS {
            return Err(invalid_redirect(format!("between 1 and {MAX_REDIRECT_URIS} redirect_uris are required")));
        }

        for uri in redirect_uris {
            validate_redirect_uri(uri)?;
        }

        let now = self.clock.now();
        let since = Timestamp(now.0 - 3_600_000);
        if repo.count_clients_since(since, false).await? >= hourly_cap {
            return Err(IdentityError::Throttled);
        }

        let client = OAuthClientRecord {
            client_id: format!("mcp_{}", random_token::<18>()),
            name,
            redirect_uris: redirect_uris.to_vec(),
            created_at: now,
            created_ip,
            revoked_at: None,
            last_used_at: None,
        };
        repo.create_client(&client).await?;

        Ok(client)
    }

    /// An active registered client.
    pub async fn connector_client(&self, client_id: &str) -> Result<OAuthClientRecord, IdentityError> {
        self.connector_repo()?
            .get_client(client_id)
            .await?
            .filter(|c| c.revoked_at.is_none())
            .ok_or_else(|| IdentityError::InvalidRequest("unknown client_id".into()))
    }

    /// Whether `client_id` is a first-party client from the configuration.
    #[must_use]
    pub fn is_first_party(&self, client_id: &str) -> bool {
        self.config.clients.iter().any(|c| c.client_id == client_id)
    }

    /// Checks the PKCE half of an authorization request. It needs no client,
    /// so it runs before a metadata document is fetched.
    pub fn check_pkce(code_challenge: &str, method: &str) -> Result<(), IdentityError> {
        if method != "S256" || code_challenge.len() != 43 {
            return Err(IdentityError::InvalidRequest("PKCE S256 code_challenge required".into()));
        }

        Ok(())
    }

    /// Checks an authorization request from a registered connector before
    /// anyone is asked for consent. Redirect URIs compare exactly.
    pub async fn check_connector_request(
        &self,
        client_id: &str,
        redirect_uri: &str,
        code_challenge: &str,
        code_challenge_method: &str,
    ) -> Result<OAuthClientRecord, IdentityError> {
        let client = self.connector_client(client_id).await?;
        if !client.redirect_uris.iter().any(|u| u == redirect_uri || loopback_match(u, redirect_uri)) {
            return Err(IdentityError::InvalidRequest("redirect_uri not registered".into()));
        }

        Self::check_pkce(code_challenge, code_challenge_method)?;

        Ok(client)
    }

    /// The person approved the connector on the consent page: records the
    /// connection and returns the one-time code for `redirect_uri`. The code
    /// never carries MFA: agents cannot use step-up.
    #[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
    pub async fn approve_connection(
        &self,
        user: UserId,
        client_id: &str,
        redirect_uri: &str,
        code_challenge: &str,
        resource: &str,
        grant: Grant,
    ) -> Result<(AgentConnection, String), IdentityError> {
        let client = self.check_connector_request(client_id, redirect_uri, code_challenge, "S256").await?;
        let repo = self.connector_repo()?;
        let now = self.clock.now();
        let connection = AgentConnection {
            id: format!("ac_{}", random_token::<12>()),
            user_id: user,
            client_id: client.client_id.clone(),
            client_name: client.name.clone(),
            redirect_host: redirect_host(redirect_uri),
            resource: resource.to_owned(),
            mode: grant.mode,
            created_at: now,
            last_used_at: None,
            revoked_at: None,
            scope: grant.scope,
        };
        repo.create_connection(&connection).await?;
        let code = random_token::<32>();
        self.sessions
            .create_oauth_code(&OAuthCode {
                code_hash: sha256_hex(code.as_bytes()),
                user_id: user,
                client_id: client.client_id,
                redirect_uri: redirect_uri.to_owned(),
                code_challenge: code_challenge.to_owned(),
                mfa: false,
                expires_at: now.plus(self.config.oauth_code_ttl),
                connection_id: Some(connection.id.clone()),
            })
            .await?;

        Ok((connection, code))
    }

    /// An active connection (not revoked).
    pub(crate) async fn active_connection(&self, id: &str) -> Result<Option<AgentConnection>, IdentityError> {
        let Some(repo) = self.connectors.as_ref() else { return Ok(None) };
        let Some(c) = repo.get_connection(id).await?.filter(|c| c.revoked_at.is_none()) else { return Ok(None) };

        // A revoked client ends its connections, even one approved meanwhile.
        let client_ok = repo.get_client(&c.client_id).await?.is_some_and(|cl| cl.revoked_at.is_none());

        Ok(client_ok.then_some(c))
    }

    /// Lists agent connections, optionally for one user.
    pub async fn list_connections(&self, user: Option<UserId>) -> Result<Vec<AgentConnection>, IdentityError> {
        Ok(self.connector_repo()?.list_connections(user).await?)
    }

    /// One agent connection by id.
    pub async fn get_connection(&self, id: &str) -> Result<Option<AgentConnection>, IdentityError> {
        Ok(self.connector_repo()?.get_connection(id).await?)
    }

    /// Ends a connection: its tokens stop working at once.
    pub async fn revoke_connection(&self, id: &str) -> Result<(), IdentityError> {
        Ok(self.connector_repo()?.revoke_connection(id, self.clock.now()).await?)
    }

    /// Lists registered OAuth clients.
    pub async fn list_clients(&self) -> Result<Vec<OAuthClientRecord>, IdentityError> {
        Ok(self.connector_repo()?.list_clients().await?)
    }

    /// Revokes a registered client and every connection made with it.
    pub async fn revoke_client(&self, client_id: &str) -> Result<(), IdentityError> {
        Ok(self.connector_repo()?.revoke_client(client_id, self.clock.now()).await?)
    }

    /// Records use of a connection, at most once a minute.
    pub async fn touch_connection(&self, c: &AgentConnection) {
        let now = self.clock.now();
        if c.last_used_at.is_some_and(|t| now.0 - t.0 < Duration::from_secs(60).as_millis() as i64) {
            return;
        }

        if let Some(repo) = self.connectors.as_ref() {
            let _ = repo.touch_connection(&c.id, now).await;
        }
    }
}

/// Invisible formatting characters (Unicode Cf) that can disguise a name:
/// bidi overrides and isolates, zero-width characters, soft hyphen, BOM.
fn is_format_char(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
}

fn invalid_redirect(m: impl Into<String>) -> IdentityError {
    IdentityError::InvalidRedirect(m.into())
}

fn clean_name(name: &str) -> Result<String, IdentityError> {
    let n: String = name.trim().chars().filter(|c| !c.is_control() && !is_format_char(*c)).collect();
    let n = n.trim().to_owned();
    if n.is_empty() || n.chars().count() > MAX_NAME_LEN {
        return Err(IdentityError::InvalidRequest(format!(
            "client_name is required (up to {MAX_NAME_LEN} characters)"
        )));
    }

    Ok(n)
}

/// A registrable redirect URI: `https` with a host, `http` on a loopback
/// host (RFC 8252), or a private-use scheme for native apps. Never a
/// fragment, wildcard, user info or a dangerous scheme.
pub fn validate_redirect_uri(uri: &str) -> Result<(), IdentityError> {
    if uri.len() > MAX_URI_LEN || uri.contains('*') || uri.contains('#') || uri.chars().any(char::is_whitespace) {
        return Err(invalid_redirect(format!("invalid redirect URI `{}`", short(uri))));
    }

    let u = url::Url::parse(uri).map_err(|_| invalid_redirect(format!("invalid redirect URI `{}`", short(uri))))?;
    if !u.username().is_empty() || u.password().is_some() {
        return Err(invalid_redirect("redirect URIs may not contain user info"));
    }

    match u.scheme() {
        "https" if u.host_str().is_some_and(|h| !h.is_empty()) => Ok(()),
        "http" if matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")) => Ok(()),
        "http" => Err(invalid_redirect("http redirect URIs must use a loopback host (127.0.0.1, [::1] or localhost)")),
        // Native apps: a reverse-domain private-use scheme (RFC 8252 §7.1),
        // such as `com.example.app`, or a known editor's scheme; never a
        // browser or OS handler scheme.
        s if !FORBIDDEN_SCHEMES.contains(&s) && (s.contains('.') || EDITOR_SCHEMES.contains(&s)) => Ok(()),
        s => Err(invalid_redirect(format!(
            "redirect URI scheme `{s}` is not allowed: use https, http on a loopback host, or a reverse-domain scheme"
        ))),
    }
}

/// What the consent page shows for a redirect URI: `host[:port]`, or the
/// scheme of a native app's private-use URI.
#[must_use]
pub fn redirect_host(uri: &str) -> String {
    match url::Url::parse(uri) {
        Ok(u) => {
            let host = match (u.host_str(), u.port()) {
                (Some(h), Some(p)) => format!("{h}:{p}"),
                (Some(h), None) => h.to_owned(),
                _ => String::new(),
            };

            if matches!(u.scheme(), "http" | "https") { host } else { format!("{}://{host}", u.scheme()) }
        }
        Err(_) => String::new(),
    }
}

/// Largest metadata document URL accepted.
const MAX_METADATA_URL: usize = 512;

/// Whether `client_id` names a metadata document (CIMD) rather than a
/// client registered here: registered ids never contain `:`.
#[must_use]
pub fn is_metadata_client_id(client_id: &str) -> bool {
    client_id.starts_with("https://") || client_id.starts_with("http://")
}

/// A metadata document URL: `https` (or `http` when `insecure`), a host, a
/// path other than `/`, and no user info, query, fragment or dot segments.
pub fn check_metadata_url(url: &str, insecure: bool) -> Result<(), IdentityError> {
    let bad = |m: &str| IdentityError::InvalidRequest(format!("client_id: {m}"));

    if url.len() > MAX_METADATA_URL || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad("not a valid metadata document URL"));
    }

    let u = url::Url::parse(url).map_err(|_| bad("not a valid metadata document URL"))?;

    match u.scheme() {
        "https" => {}
        "http" if insecure => {}
        _ => return Err(bad("a metadata document URL must use https")),
    }

    if u.host_str().is_none_or(str::is_empty) || !u.username().is_empty() || u.password().is_some() {
        return Err(bad("a metadata document URL needs a host and no user info"));
    }

    if u.query().is_some() || u.fragment().is_some() {
        return Err(bad("a metadata document URL has no query or fragment"));
    }

    // The parser removes `.` and `..`: a URL that changed was not canonical.
    if u.path() == "/" || u.as_str() != url {
        return Err(bad("a metadata document URL needs a path and must be in canonical form"));
    }

    Ok(())
}

/// Validates a metadata document (CIMD) for `client_id`; returns the name
/// and redirect URIs to record. The document must name itself, list valid
/// redirect URIs, and allow a public client (`none`), the only kind Forge
/// accepts. Unknown fields are ignored.
pub fn parse_metadata_document(client_id: &str, doc: &Value) -> Result<(String, Vec<String>), IdentityError> {
    let bad = |m: &str| IdentityError::InvalidRequest(format!("client metadata document: {m}"));
    let Some(doc) = doc.as_object() else { return Err(bad("not a JSON object")) };

    if doc.get("client_id").and_then(Value::as_str) != Some(client_id) {
        return Err(bad("client_id must equal the document's URL"));
    }

    let name = doc.get("client_name").and_then(Value::as_str).ok_or_else(|| bad("client_name is required"))?;
    let name = clean_name(name)?;

    let uris: Vec<String> = match doc.get("redirect_uris").and_then(Value::as_array) {
        Some(a) if a.iter().all(Value::is_string) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => return Err(bad("redirect_uris must be a list of strings")),
    };

    if uris.is_empty() || uris.len() > MAX_REDIRECT_URIS {
        return Err(invalid_redirect(format!("between 1 and {MAX_REDIRECT_URIS} redirect_uris are required")));
    }

    for uri in &uris {
        validate_redirect_uri(uri)?;
    }

    // A public client: `none` as its method, or among the methods it supports.
    let method = doc.get("token_endpoint_auth_method").and_then(Value::as_str);
    let supported = doc
        .get("token_endpoint_auth_methods_supported")
        .and_then(Value::as_array)
        .is_some_and(|m| m.iter().any(|v| v.as_str() == Some("none")));

    if !(method.is_none_or(|m| m == "none") || supported) {
        return Err(bad("the client must support token_endpoint_auth_method none"));
    }

    let has = |field: &str, want: &str| {
        doc.get(field).and_then(Value::as_array).is_none_or(|a| a.iter().any(|v| v.as_str() == Some(want)))
    };

    if !has("grant_types", "authorization_code") || !has("response_types", "code") {
        return Err(bad("the client must use the authorization code flow"));
    }

    Ok((name, uris))
}

fn short(s: &str) -> String {
    s.chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uris_are_strict() {
        for ok in [
            "https://claude.ai/api/mcp/auth_callback",
            "http://127.0.0.1:33418/callback",
            "http://localhost:6274/oauth/callback",
            "http://[::1]:8080/cb",
            "cursor://anysphere.cursor-retrieval/oauth/callback",
            "vscode://vscode.github-authentication/did-authenticate",
            "com.example.agent:/oauth/callback",
        ] {
            assert!(validate_redirect_uri(ok).is_ok(), "{ok}");
        }

        for bad in [
            "https://*.example.com/cb",
            "https://example.com/cb#frag",
            "http://example.com/cb",
            "https://user:pw@example.com/cb",
            "javascript:alert(1)",
            "data:text/html,x",
            "file:///etc/passwd",
            "not a uri",
            "vbscript:x",
            "ms-msdt:/id",
            "search-ms:query=x",
            "mailto:a@b.c",
        ] {
            assert!(validate_redirect_uri(bad).is_err(), "{bad}");
        }
    }

    const DOC_URL: &str = "https://chatgpt.example/oauth/client.json";

    fn doc() -> Value {
        serde_json::json!({
            "client_id": DOC_URL,
            "client_name": "Example agent",
            "redirect_uris": ["https://chatgpt.example/connector_platform_oauth_redirect"],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
            "token_endpoint_auth_method": "private_key_jwt",
        })
    }

    #[test]
    fn metadata_document_urls_are_strict() {
        assert!(check_metadata_url(DOC_URL, false).is_ok());
        assert!(is_metadata_client_id(DOC_URL) && !is_metadata_client_id("mcp_abc"));

        for bad in [
            "http://chatgpt.example/client.json",
            "https://chatgpt.example/",
            "https://chatgpt.example",
            "https://chatgpt.example/a/../client.json",
            "https://chatgpt.example/client.json?x=1",
            "https://chatgpt.example/client.json#f",
            "https://u:p@chatgpt.example/client.json",
            "https://CHATGPT.example/client.json",
            "ftp://chatgpt.example/client.json",
        ] {
            assert!(check_metadata_url(bad, false).is_err(), "{bad}");
        }

        assert!(check_metadata_url("http://127.0.0.1:8080/client.json", true).is_ok(), "labs");
    }

    #[test]
    fn metadata_documents_name_themselves_and_stay_public() {
        let (name, uris) = parse_metadata_document(DOC_URL, &doc()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(name, "Example agent");
        assert_eq!(uris, ["https://chatgpt.example/connector_platform_oauth_redirect"]);

        let with = |k: &str, v: Value| {
            let mut d = doc();
            d[k] = v;
            parse_metadata_document(DOC_URL, &d)
        };

        assert!(with("client_id", serde_json::json!("https://evil.example/client.json")).is_err());
        assert!(with("client_name", Value::Null).is_err());
        assert!(with("redirect_uris", serde_json::json!([])).is_err());
        assert!(with("redirect_uris", serde_json::json!(["http://evil.example/cb"])).is_err());
        assert!(with("token_endpoint_auth_methods_supported", serde_json::json!(["private_key_jwt"])).is_err());
        assert!(with("grant_types", serde_json::json!(["client_credentials"])).is_err());
        assert!(with("response_types", serde_json::json!(["token"])).is_err());
        assert!(parse_metadata_document(DOC_URL, &serde_json::json!([])).is_err());
    }

    #[test]
    fn loopback_redirects_match_on_any_port_only() {
        let reg = "http://localhost:7777/oauth/callback";
        assert!(loopback_match(reg, "http://localhost:51234/oauth/callback"));
        assert!(loopback_match("http://127.0.0.1:1/cb", "http://127.0.0.1:2/cb"));
        assert!(!loopback_match(reg, "http://127.0.0.1:51234/oauth/callback"), "host differs");
        assert!(!loopback_match(reg, "http://localhost:51234/other"), "path differs");
        assert!(!loopback_match(reg, "http://localhost:51234/oauth/callback?x=1"), "query differs");
        assert!(!loopback_match("https://claude.ai/cb", "https://claude.ai:8443/cb"), "only loopback");
    }

    #[test]
    fn resources_compare_without_case_in_scheme_and_host() {
        use crate::service::same_resource;

        assert!(same_resource("HTTPS://Forge.Example.com/mcp", "https://forge.example.com/mcp"));
        assert!(same_resource("https://forge.example.com/mcp/", "https://forge.example.com/mcp"));
        assert!(!same_resource("https://forge.example.com/MCP", "https://forge.example.com/mcp"));
        assert!(!same_resource("https://forge.example.com/mcp#x", "https://forge.example.com/mcp"));
        assert!(!same_resource("https://other.example.com/mcp", "https://forge.example.com/mcp"));
    }

    #[test]
    fn consent_shows_the_redirect_host() {
        assert_eq!(redirect_host("https://claude.ai/api/mcp/auth_callback"), "claude.ai");
        assert_eq!(redirect_host("http://127.0.0.1:33418/callback"), "127.0.0.1:33418");
        assert_eq!(redirect_host("cursor://anysphere.cursor-retrieval/cb"), "cursor://anysphere.cursor-retrieval");
        assert_eq!(clean_name("Cla\u{202E}ude\u{200B}").ok().as_deref(), Some("Claude"));
    }
}
