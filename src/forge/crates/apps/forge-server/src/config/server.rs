//! The server configuration: its fields, defaults and the public URL check.

use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

use super::*;
use forge_nodes::agent_keys::AgentTlsSettings;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ServerConfig {
    /// Directory for the SQLite database, CA, keys and plugin artifacts.
    pub data_dir: PathBuf,
    /// `sqlite:...` or `postgres://...`; defaults to `<data_dir>/forge.db`.
    /// Older single-line form of `[database]`; when set it wins.
    pub database_url: Option<String>,
    /// The operational (transactional) database.
    pub database: DatabaseSettings,
    /// The analytics database: node history and logs.
    pub analytics: AnalyticsSettings,
    /// REST API + UI listener. Bind to localhost and put Caddy in front for
    /// public TLS, or bind privately.
    pub api_listen: SocketAddr,
    /// Agent mTLS listener.
    pub agent_listen: SocketAddr,
    /// Names/IPs in the agent listener's certificate.
    pub agent_hostnames: Vec<String>,
    /// Pinned external URL of the API/UI (D-167). Optional: unset means
    /// "auto", and request-time links use the address the client used.
    /// Background links (alerts, OIDC) need it, the runtime public address,
    /// or the address an administrator last signed in on.
    pub public_url: Option<String>,
    /// Agent endpoint printed in enrollment instructions.
    pub agent_public_url: String,
    /// Mark session cookies `Secure` (keep `true` outside local development).
    pub cookie_secure: bool,
    /// Serve the built UI from this directory.
    pub ui_dir: Option<PathBuf>,
    /// API URL as reachable *from managed nodes* (installer downloads).
    /// Defaults to `public_url`.
    pub node_public_url: Option<String>,
    /// Directory with `forge-agent-linux-<arch>` binaries handed to nodes.
    /// Defaults to `<data_dir>/dist`.
    pub agent_dist_dir: Option<PathBuf>,
    /// Seconds the hub holds an idle long-poll before answering.
    pub heartbeat_hold_secs: u32,
    /// Agents not seen for this long are marked offline.
    pub offline_after_secs: u32,
    /// Seconds a container shell waits for the node to start it.
    pub container_shell_open_secs: u32,
    /// Path of `forge-plugin-runner`; defaults to the binary next to this one.
    pub plugin_runner: Option<PathBuf>,
    /// Trusted plugin publishers.
    pub trusted_publishers: Vec<TrustedPublisher>,
    pub oidc: Option<OidcSettings>,
    pub jobs: JobSettings,
    /// Deployment environment (shown in the console; production warns
    /// loudly when MFA is not required).
    pub environment: DeploymentMode,
    /// **Deprecated** alias of `[security] require_mfa = false`.
    pub dev_skip_mfa: bool,
    /// MFA requirement and the login challenge.
    pub security: SecuritySettings,
    /// `storage_allow_loopback` from before D-180 (Object Storage, gone).
    /// Accepted and ignored, with a warning, so an old `forge.toml` still
    /// loads.
    pub storage_allow_loopback: Option<bool>,
    /// Self-update from the Forge release feed.
    pub update: UpdateSettings,
    /// Forge-managed SFTP gateway for temporary file access.
    pub sftp: SftpSettings,
    /// `[remote_access]` from before D-100 (WireGuard remote access, gone).
    /// Accepted and ignored, with a warning, so an old `forge.toml` still
    /// loads.
    pub remote_access: Option<toml::Table>,
    /// MCP endpoint for AI agents (connectors).
    pub mcp: McpSettings,
    /// Fleet-wide local names in every node's hosts file (D-084).
    pub names: NameSettings,
    /// The server host's forge-dns, the second tier behind each node's
    /// (D-175). Off while `listen` is empty.
    pub dns: DnsSettings,
    /// Alert rules and alarms (D-087).
    pub alerts: AlertSettings,
    /// The audit log's checkpoints (D-303).
    pub audit: AuditSettings,
    /// Port tunnels from the CLI (D-091, D-100).
    pub tunnels: TunnelSettings,
    /// The control-plane key agents pin and its rotation (D-167).
    pub agent_tls: AgentTlsSettings,
    /// The file this configuration was read from (set by `load`).
    #[serde(skip)]
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct JobSettings {
    pub lease_secs: u64,
    pub concurrency: usize,
    pub poll_ms: u64,
}

impl Default for JobSettings {
    fn default() -> Self {
        Self { lease_secs: 30, concurrency: 8, poll_ms: 500 }
    }
}

/// Fallback console URL for background node work when no `public_url` or
/// `node_public_url` is configured.
pub const DEFAULT_PUBLIC_URL: &str = "http://localhost:3880";

/// Checks that a configured console URL is one browsers and nodes can
/// reach: an `http`/`https` origin whose host is not a wildcard address
/// (`0.0.0.0`, `::`), which listeners accept but no client can dial.
pub fn check_reachable_url(url: &str) -> anyhow::Result<()> {
    let canonical = crate::public_address::validate(url).map_err(|e| anyhow::anyhow!("{e}"))?;
    let u = url::Url::parse(&canonical)?;
    let unspecified = match u.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => ip.is_unspecified(),
        Some(url::Host::Domain(_)) => false,
        None => true,
    };

    if unspecified {
        anyhow::bail!(
            "`{url}` is a listen-everywhere address, not one a browser can open; use this machine's name or IP, or leave public_url unset"
        );
    }

    Ok(())
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from(".forge-data"),
            database_url: None,
            database: DatabaseSettings::default(),
            analytics: AnalyticsSettings::default(),
            api_listen: SocketAddr::from(([127, 0, 0, 1], 3880)),
            agent_listen: SocketAddr::from(([0, 0, 0, 0], 3843)),
            agent_hostnames: vec!["localhost".into(), "127.0.0.1".into()],
            public_url: None,
            agent_public_url: "https://localhost:3843".into(),
            cookie_secure: true,
            ui_dir: None,
            node_public_url: None,
            agent_dist_dir: None,
            update: UpdateSettings::default(),
            sftp: SftpSettings::default(),
            remote_access: None,
            mcp: McpSettings::default(),
            names: NameSettings::default(),
            dns: DnsSettings::default(),
            alerts: AlertSettings::default(),
            audit: AuditSettings::default(),
            tunnels: TunnelSettings::default(),
            agent_tls: AgentTlsSettings::default(),
            config_path: None,
            heartbeat_hold_secs: 25,
            offline_after_secs: 90,
            container_shell_open_secs: 15,
            plugin_runner: None,
            trusted_publishers: vec![],
            oidc: None,
            jobs: JobSettings::default(),
            environment: DeploymentMode::Production,
            dev_skip_mfa: false,
            security: SecuritySettings::default(),
            storage_allow_loopback: None,
        }
    }
}
