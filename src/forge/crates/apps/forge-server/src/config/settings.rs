//! The settings sections: SFTP, tunnels, alerts, names, DNS, MCP, security, updates and OIDC.

use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SftpSettings {
    /// Run the SFTP gateway and allow temporary access grants.
    pub enabled: bool,
    /// SFTP listener.
    pub listen: SocketAddr,
    /// Host name clients connect to (shown with each grant); defaults to the
    /// host of `public_url`.
    pub public_host: Option<String>,
    /// Port clients connect to, if a proxy maps it; defaults to `listen`'s.
    pub public_port: Option<u16>,
    /// Longest lifetime of a grant, in hours.
    pub max_hours: u32,
    /// Allow grants that never expire (issued only by callers with
    /// `file.admin`). Off by default: `max_hours` then caps every grant.
    pub allow_never_expiry: bool,
}

impl Default for SftpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            listen: SocketAddr::from(([0, 0, 0, 0], 2022)),
            public_host: None,
            public_port: None,
            max_hours: 7 * 24,
            allow_never_expiry: false,
        }
    }
}

/// `[tunnels]`: limits and lifetimes for port tunnels (D-091, D-100).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TunnelSettings {
    /// Open tunnels one user may have.
    pub max_per_user: u32,
    /// Tunnel connections to one node at once.
    pub max_connections_per_node: u32,
    /// Tunnel connections on this server at once.
    pub max_connections: u32,
    /// A connection without traffic for this long is closed (seconds).
    pub idle_timeout_secs: u32,
    /// Lifetime of a tunnel opened without `--for` (hours).
    pub default_lifetime_hours: u32,
    /// Longest lifetime a tunnel or a tunnel grant may ask for (hours, at
    /// most 168). A grant's own expiry caps tunnels opened through it.
    pub max_lifetime_hours: u32,
    /// Allow tunnels and grants that never expire (issued only by callers
    /// with `access.manage`). Off by default: `max_lifetime_hours` then caps
    /// everything.
    pub allow_never_expiry: bool,
}

impl Default for TunnelSettings {
    fn default() -> Self {
        Self {
            max_per_user: 8,
            max_connections_per_node: 32,
            max_connections: 256,
            idle_timeout_secs: 900,
            default_lifetime_hours: 8,
            max_lifetime_hours: 168,
            allow_never_expiry: false,
        }
    }
}

impl TunnelSettings {
    #[must_use]
    pub fn default_lifetime_ms(&self) -> i64 {
        i64::from(self.default_lifetime_hours) * 3_600_000
    }

    #[must_use]
    pub fn max_lifetime_ms(&self) -> i64 {
        i64::from(self.max_lifetime_hours) * 3_600_000
    }
}

/// `[alerts]`: limits for alert rules (D-087) and where notifications may
/// be sent (D-110).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AlertSettings {
    /// Most alert rules one workspace may have; each pass costs rules × series.
    pub max_rules_per_workspace: u32,
    /// Notification channels may use `http://` URLs. Messages then travel
    /// unencrypted.
    pub webhook_allow_http: bool,
    /// Notification channels may target private networks (RFC 1918,
    /// carrier-grade NAT, IPv6 unique local). Link-local and metadata
    /// addresses stay refused.
    pub webhook_allow_private: bool,
    /// Notification channels may target this host's loopback interface
    /// (tests and single-host labs).
    pub webhook_allow_loopback: bool,
    /// Attempts per notification before it is recorded as failed.
    pub delivery_attempts: u32,
    /// Wait before the first retry, in seconds; it doubles per attempt.
    pub delivery_retry_base_secs: u64,
    /// Longest wait between two attempts, in seconds.
    pub delivery_retry_max_secs: u64,
    /// Milliseconds between two alert evaluation passes.
    pub evaluate_interval_ms: u64,
    /// Milliseconds between two notification plan-and-send passes.
    pub deliver_interval_ms: u64,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            max_rules_per_workspace: 200,
            webhook_allow_http: false,
            webhook_allow_private: false,
            webhook_allow_loopback: false,
            delivery_attempts: 6,
            delivery_retry_base_secs: 30,
            delivery_retry_max_secs: 900,
            evaluate_interval_ms: 15_000,
            deliver_interval_ms: 5_000,
        }
    }
}

/// `[names]`: the fleet's names in every node's hosts file (D-084).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NameSettings {
    /// Send every node the names of the workspace's nodes and services.
    pub enabled: bool,
    /// Suffix of every name (`<node>.<suffix>`, `<node>.<cluster>.<suffix>`).
    pub suffix: String,
    /// Also write the names into the hosts files of Forge containers.
    pub containers: bool,
}

impl Default for NameSettings {
    fn default() -> Self {
        Self { enabled: true, suffix: forge_catalog::names::DEFAULT_SUFFIX.into(), containers: true }
    }
}

/// `[dns]`: the server host's forge-dns.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DnsSettings {
    /// Addresses nodes reach this host's forge-dns on (`192.0.2.10:53`).
    /// Empty: no server-host tier; `names.json` is not written here.
    pub listen: Vec<std::net::SocketAddrV4>,
    /// Resolvers forge-dns forwards other names to (default: the host's).
    pub upstreams: Vec<std::net::SocketAddr>,
    /// Where the server writes `names.json` for its forge-dns. Default
    /// `/var/lib/forge-dns/names.json`: a world-readable folder, because the
    /// data folder is private to the server and forge-dns runs as its own user.
    pub records_file: Option<PathBuf>,
}

impl DnsSettings {
    /// The `names.json` this host's forge-dns reads.
    #[must_use]
    pub fn records_path(&self) -> PathBuf {
        self.records_file
            .clone()
            .unwrap_or_else(|| PathBuf::from("/var/lib/forge-dns").join(forge_catalog::names::RECORDS_FILE))
    }

    /// The addresses containers and nodes use as the second resolver.
    #[must_use]
    pub fn second_tier(&self) -> Vec<std::net::Ipv4Addr> {
        self.listen.iter().map(|a| *a.ip()).collect()
    }
}

/// MCP for AI agents (issue #6): `/mcp`, OAuth discovery, dynamic client
/// registration and consent.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct McpSettings {
    /// Serve `/mcp` and let connectors register and ask for consent.
    pub enabled: bool,
    /// The highest mode a person may give a connector.
    pub max_mode: forge_core::model::AgentMode,
    /// Dynamic client registrations accepted per hour (all callers). Also
    /// caps new clients known by a metadata document.
    pub registrations_per_hour: u64,
    /// Labs and tests only: client metadata documents may be read over
    /// `http` and from private and loopback addresses.
    pub metadata_allow_local: bool,
    /// Audit each MCP read of file contents, logs or the audit log
    /// (`mcp.tool.read`, without contents, D-367).
    pub audit_reads: bool,
    /// Offer the read-only preview tools (projects, alarms, alert rules,
    /// logs, deployments, releases, sites), with field allowlists (D-369).
    pub preview_tools: bool,
    /// Offer the release and service tools: roll out or roll back a release,
    /// start, stop or restart a service instance (D-370). Off until the MCP
    /// threat model is signed off.
    pub lifecycle_tools: bool,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_mode: forge_core::model::AgentMode::Auto,
            registrations_per_hour: 30,
            metadata_allow_local: false,
            audit_reads: true,
            preview_tools: false,
            lifecycle_tools: false,
        }
    }
}

/// `[security]`: whether MFA is required and the login challenge (D-064).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SecuritySettings {
    /// Opt-in hardening: MFA-guarded actions need a verified second factor
    /// (`forge-server mfa on`). Off by default: MFA is each user's choice and
    /// protects their sign-in only; sign-in always asks an enrolled user for
    /// the code.
    pub require_mfa: bool,
    /// Sign-in needs a solved proof-of-work challenge (brute-force guard).
    pub login_challenge: bool,
    /// Failed sign-ins (per sign-in name, or per client address) after which
    /// the next sign-in also needs the image CAPTCHA. `0` turns it off.
    pub captcha_after_failures: u32,
    /// Absolute lifetime of an app's refresh token in days, counted from the
    /// original sign-in; refreshing never extends it (1-365).
    pub refresh_token_days: u32,
    /// Reverse proxies (IP addresses or CIDRs) whose `X-Forwarded-For` is
    /// trusted to find the client address for per-address sign-in limits.
    pub trusted_proxies: Vec<String>,
    /// API keys and service-account tokens marked elevated may run
    /// MFA-guarded actions without a prompt (D-097). When false, no elevated
    /// token can be created and existing ones act as normal tokens.
    pub allow_elevated_tokens: bool,
    /// Days after which webhooks and tag watches may no longer reuse the
    /// approval of a service's privileged settings (D-306); `0`: no limit.
    pub privileged_approval_days: u32,
    /// `[security.access]`: who may reach the control plane (D-161).
    pub access: AccessSettings,
    /// `[security.rate_limit]`: requests per client address (D-161).
    pub rate_limit: RateLimitSettings,
}

/// `[security.access]`: CIDR lists (IP addresses or `addr/prefix`). Agents
/// use their own listener and are not affected.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AccessSettings {
    /// When not empty, only these reach the console, API, MCP and OAuth.
    pub allow: Vec<String>,
    /// Refused everywhere, before any other check.
    pub deny: Vec<String>,
    /// When not empty, only these may call deploy webhooks (`/hooks/*`).
    pub webhooks_allow: Vec<String>,
    /// When not empty, only these may fetch the node installers and agent
    /// downloads (`/install.sh`, `/install.ps1`, `/agent/download/*`).
    pub nodes_allow: Vec<String>,
}

/// `[security.rate_limit]`: a sliding minute per client address.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RateLimitSettings {
    pub enabled: bool,
    /// Requests from one address (an IPv6 /64) per minute.
    pub per_ip_per_minute: u32,
    /// Enrollment attempts from one address per minute, on the agent
    /// listener. It slows guessing of enrollment tokens. Read from the
    /// config file only (D-213); raise it only for test rigs such as
    /// `fleet-sim`, where every agent shares one address.
    pub enroll_per_minute: u32,
}

/// Default for `[security.rate_limit] enroll_per_minute`.
pub const DEFAULT_ENROLL_PER_MINUTE: u32 = 20;
/// Lowest accepted `enroll_per_minute`: a handful of nodes behind one NAT can
/// still enroll together.
pub const MIN_ENROLL_PER_MINUTE: u32 = 5;

impl Default for RateLimitSettings {
    fn default() -> Self {
        Self { enabled: true, per_ip_per_minute: 1200, enroll_per_minute: DEFAULT_ENROLL_PER_MINUTE }
    }
}

impl SecuritySettings {
    /// [`privileged_approval_days`](Self::privileged_approval_days) as a
    /// time; `None`: no limit.
    #[must_use]
    pub fn approval_max_age(&self) -> Option<std::time::Duration> {
        let days = u64::from(self.privileged_approval_days);

        (days > 0).then(|| std::time::Duration::from_secs(days * 24 * 3600))
    }
}

impl Default for SecuritySettings {
    fn default() -> Self {
        Self {
            require_mfa: forge_identity::mfa_config::DEFAULT_REQUIRED,
            login_challenge: true,
            captcha_after_failures: 2,
            refresh_token_days: 30,
            trusted_proxies: Vec::new(),
            allow_elevated_tokens: true,
            privileged_approval_days: 0,
            access: AccessSettings::default(),
            rate_limit: RateLimitSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct UpdateSettings {
    /// Check the feed every six hours and offer updates in the console.
    pub enabled: bool,
    /// GitHub "latest release" API URL (or a mirror with the same shape).
    pub feed_url: String,
    /// Base64url Ed25519 key releases are signed with; defaults to Forge's.
    pub public_key: Option<String>,
    /// GitHub-compatible "list releases" URL; default: `feed_url` without
    /// its trailing `/latest`.
    pub releases_url: Option<String>,
    /// How long one batch of an agent rollout (and one node's update) may
    /// take: waiting for an offline node, the download, the swap and the
    /// reconnect. A node still offline at the end is skipped. Seconds,
    /// 1 to 86400; default 1800.
    pub agent_batch_timeout_secs: u64,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            feed_url: crate::update::DEFAULT_FEED.into(),
            public_key: None,
            releases_url: None,
            agent_batch_timeout_secs: 1800,
        }
    }
}

impl UpdateSettings {
    /// [`agent_batch_timeout_secs`](Self::agent_batch_timeout_secs), clamped
    /// to 1 s .. 24 h.
    #[must_use]
    pub fn agent_batch_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.agent_batch_timeout_secs.clamp(1, 86_400))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustedPublisher {
    pub publisher: String,
    /// Base64url Ed25519 public key.
    pub public_key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OidcSettings {
    pub issuer_url: String,
    pub client_id: String,
    /// Name of the environment variable holding the client secret.
    pub client_secret_env: String,
    #[serde(default)]
    pub auto_provision: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AuditSettings {
    /// An existing folder on other storage (a network share, another disk)
    /// where a copy of the audit log's signed checkpoints goes.
    pub checkpoint_dir: Option<std::path::PathBuf>,
    /// Days terminals and their commands are kept (D-325, D-334), 1 to 3650.
    pub command_days: u32,
}

impl Default for AuditSettings {
    fn default() -> Self {
        Self { checkpoint_dir: None, command_days: 180 }
    }
}
