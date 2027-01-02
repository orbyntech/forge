//! Site spec types, limits, defaults and query-string masking.

use serde::{Deserialize, Serialize};

use super::*;

/// Managed site configs on the edges.
pub const SITES_DIR: &str = "/etc/nginx/forge/sites";
/// Operator-edited custom config snippets on the edges.
pub const CUSTOM_DIR: &str = "/etc/nginx/forge/custom";
/// Webroot for ACME HTTP-01 challenges.
pub const ACME_ROOT: &str = "/var/www/forge-acme";
/// Uploaded certificates on the edges (root only, files 0600).
pub const TLS_DIR: &str = "/etc/nginx/forge/tls";

/// How requests are spread over upstreams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Balance {
    #[default]
    RoundRobin,
    LeastConn,
    IpHash,
}

/// How an endpoint serves TLS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tls {
    /// Plain HTTP only.
    #[default]
    Off,
    /// Let's Encrypt via certbot (HTTP-01, webroot); needs Certbot on the node.
    /// Certbot's timer renews it.
    Acme,
    /// A certificate uploaded to Forge (`cert_id`); Forge sends the chain and
    /// key to the edges when the endpoint is applied.
    Uploaded,
}

/// Certificate chain and private key for an uploaded certificate. Filled in
/// by the control plane only on the command sent to an edge (never stored in
/// job payloads); `Debug` never prints the key.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CertMaterial {
    pub chain_pem: String,
    pub key_pem: String,
}

impl std::fmt::Debug for CertMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CertMaterial")
            .field("chain_pem", &self.chain_pem.len())
            .field("key_pem", &"<redacted>")
            .finish()
    }
}

/// One endpoint (Nginx site) as configured on its edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteSpec {
    /// Slug used for file names.
    pub name: String,
    /// Host names (`example.com`, `*.example.com`). The first is the primary.
    pub domains: Vec<String>,
    /// Port of the plain HTTP server (80 unless changed; Let's Encrypt needs 80).
    #[serde(default = "http_port", skip_serializing_if = "is_http_port")]
    pub http_port: u16,
    /// Port of the HTTPS server (with TLS).
    #[serde(default = "https_port", skip_serializing_if = "is_https_port")]
    pub https_port: u16,
    /// What the default `/` rule does. Old rows have none: a proxy.
    #[serde(default, skip_serializing_if = "RuleKind::is_proxy")]
    pub kind: RuleKind,
    /// Active upstreams `host:port`. May be left out when the API resolves
    /// them from typed targets; [`SiteSpec::validate`] still needs one for a
    /// proxy or load balancer.
    #[serde(default)]
    pub upstreams: Vec<String>,
    /// Standby upstreams (`backup`): used only when every active one is down.
    #[serde(default)]
    pub standby: Vec<String>,
    /// Relative weights of active upstreams (`host:port` → 1–1000); an
    /// upstream not listed weighs 100. Filled in by the control plane while
    /// a rollout shifts traffic between two copies of a service (#73).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub weights: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    pub balance: Balance,
    /// Proxy options of the default rule.
    #[serde(default, skip_serializing_if = "ProxyOptions::is_default")]
    pub proxy: ProxyOptions,
    /// The default rule's redirect (with [`RuleKind::Redirect`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<RedirectTo>,
    /// The default rule's directory (with [`RuleKind::Static`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub static_root: Option<StaticRoot>,
    /// Further path rules, matched before the default rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RouteRule>,
    #[serde(default)]
    pub tls: Tls,
    /// Contact for Let's Encrypt.
    #[serde(default)]
    pub acme_email: String,
    /// Uploaded certificate id (with [`Tls::Uploaded`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub cert_id: String,
    /// See [`CertMaterial`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<CertMaterial>,
    /// The other edges serving this endpoint (`host` or `host:port`), filled
    /// in per edge by the control plane. With Let's Encrypt, a challenge this
    /// edge does not hold is asked of its peers, so every edge can issue its
    /// own certificate while DNS points at any of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acme_peers: Vec<String>,
    /// Redirect HTTP to HTTPS (with TLS).
    #[serde(default = "yes")]
    pub force_https: bool,
    /// `Strict-Transport-Security` on the HTTPS server.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub hsts: bool,
    #[serde(default = "yes")]
    pub websockets: bool,
    /// `client_max_body_size` in MB.
    #[serde(default = "body")]
    pub max_body_mb: u32,
    /// Requests per second per client IP (0 = unlimited).
    #[serde(default)]
    pub rate_limit: u32,
    /// Requests allowed above the rate before refusing (0 = twice the rate).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rate_burst: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gzip: Option<GzipSpec>,
    #[serde(default, skip_serializing_if = "AccessSpec::is_default")]
    pub access: AccessSpec,
    /// Domain and path redirects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redirects: Vec<RedirectRule>,
    /// The custom configuration file: free directives included inside the
    /// `server` block(s), checked against an allowlist.
    #[serde(default)]
    pub custom: String,
    /// Main access log format in this site's `server` blocks: `combined`
    /// (empty = default), `json` or `off`. Filled in per edge by the control
    /// plane from the cluster ingress profile; the Forge traffic log is
    /// written either way.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub access_log: String,
    /// What this site's own access log keeps of each request's query
    /// string: `full` (default), `masked` (values of secret keys replaced)
    /// or `off` (path only). The traffic log never holds the URI.
    #[serde(default, skip_serializing_if = "QueryLogging::is_full")]
    pub access_log_query: QueryLogging,
    /// More query keys to mask with `masked`, besides [`SECRET_QUERY_KEYS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub access_log_mask_keys: Vec<String>,
    /// Also answers names no endpoint serves, and the bare address.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default_site: bool,
    /// Drop request headers with dots or other unusual characters; turn off
    /// for apps that need them, such as object storage.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub ignore_invalid_headers: bool,
    /// Security headers on every answer.
    #[serde(default, skip_serializing_if = "SecurityHeaders::is_default")]
    pub headers: SecurityHeaders,
    /// Answer every request with 503 and the page of `unavailable`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maintenance: bool,
    /// The page for a stopped app; `None` shows Nginx's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<UnavailablePage>,
}

/// What a site's access log keeps of the query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryLogging {
    #[default]
    Full,
    Masked,
    Off,
}

impl QueryLogging {
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
    pub(crate) fn is_full(&self) -> bool {
        *self == Self::Full
    }
}

/// Query keys whose values `masked` replaces: tokens apps must put in URLs
/// (SignalR `access_token`, presigned S3 URLs, OAuth callbacks, reset links).
pub const SECRET_QUERY_KEYS: [&str; 11] = [
    "access_token",
    "token",
    "code",
    "sig",
    "signature",
    "X-Amz-Signature",
    "X-Amz-Credential",
    "X-Amz-Security-Token",
    "password",
    "key",
    "id_token",
];
/// A query key a site may add to the masked ones.
pub(crate) fn valid_query_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 64 && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// How many occurrences of one key a masked access log hides.
pub(crate) const MASK_PASSES: usize = 3;

/// Most extra keys a site may mask.
pub(crate) const MAX_MASK_KEYS: usize = 20;

pub(crate) const fn yes() -> bool {
    true
}
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) const fn is_true(b: &bool) -> bool {
    *b
}
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) const fn is_zero(n: &u32) -> bool {
    *n == 0
}
pub(crate) const fn body() -> u32 {
    25
}
pub(crate) const fn http_port() -> u16 {
    80
}
pub(crate) const fn https_port() -> u16 {
    443
}
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) const fn is_http_port(p: &u16) -> bool {
    *p == 80
}
#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) const fn is_https_port(p: &u16) -> bool {
    *p == 443
}
