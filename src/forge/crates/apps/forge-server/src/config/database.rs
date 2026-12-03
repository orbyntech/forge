//! Database and analytics settings, and composing and redacting database URLs.

use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

#[cfg(test)]
use super::*;

/// Default name of the operational database on a database server.
pub const DEFAULT_DB_NAME: &str = "forge_op";
/// Suffix of the analytics database name (`forge_op` → `forge_op_analytics`).
pub const ANALYTICS_DB_SUFFIX: &str = "_analytics";

/// `[database]`: the operational database.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct DatabaseSettings {
    /// Server address without the database name and without a password,
    /// e.g. `postgres://forge@db1:5432`. Unset: SQLite in `data_dir`.
    pub url: Option<String>,
    /// Database name on that server (default `forge_op`).
    pub name: Option<String>,
    /// File holding the password (mode 0600). `FORGE_DATABASE_PASSWORD`
    /// overrides it. Never put the password in `url`.
    pub password_file: Option<PathBuf>,
    /// Read from `password_file` or the environment by `load`.
    #[serde(skip)]
    pub password: Option<String>,
}

/// Which engine stores analytics (node history, logs).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, serde::Serialize, clap::ValueEnum, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AnalyticsEngine {
    /// No analytics: live views only.
    Off,
    /// The ClickHouse engine run by Forge itself on `127.0.0.1` (a separate,
    /// supervised process; the engine is a separate download). `chdb` is
    /// accepted as an alias.
    #[serde(alias = "chdb")]
    #[value(alias = "chdb")]
    Embedded,
    /// A ClickHouse server, local or remote.
    Clickhouse,
    /// DuckDB inside the analytics worker (D-143): no separate engine
    /// process, one database file per day under `<data_dir>/analytics/duckdb`.
    /// The default (D-144): small and medium installs.
    #[default]
    Duckdb,
    /// A PostgreSQL database (small installs).
    Postgres,
    /// Rows kept in the analytics worker's memory only, for tests and
    /// trials: nothing survives a restart.
    Memory,
}

/// `[analytics]`: the analytics database.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsSettings {
    pub engine: AnalyticsEngine,
    /// Server address for `clickhouse` and `postgres`, without a password.
    pub url: Option<String>,
    /// Database name (default: the operational name + `_analytics`).
    pub name: Option<String>,
    /// File holding the password; `FORGE_ANALYTICS_PASSWORD` overrides it.
    pub password_file: Option<PathBuf>,
    pub retention: AnalyticsRetention,
    /// `embedded`: the loopback HTTP port of the engine.
    pub embedded_port: u16,
    /// `embedded`: memory cap of the engine in MiB.
    pub embedded_memory_mb: u32,
    /// `duckdb`: the memory limit of DuckDB in MiB (setting `memory_budget_mb`).
    pub duckdb_memory_mb: u32,
    /// `embedded`: the engine binary; default `<data_dir>/analytics/bin/clickhouse`.
    pub embedded_binary: Option<PathBuf>,
    /// `embedded`: CPU cap of the engine in vCPUs, rounded up to whole
    /// CPUs it is pinned to (`0`: none).
    pub cpu_quota_vcpu: f64,
    /// Removed (D-140): the memory budget is the engine's hard cap. Still
    /// accepted so an older `forge.toml` loads; ignored with a warning.
    #[serde(rename = "memory_limit_mb")]
    pub removed_memory_limit_mb: Option<u32>,
    /// Log ingest refuses batches while the engine has less free disk, MiB.
    pub min_free_disk_mb: u32,
    pub search: AnalyticsSearch,
    pub ingest: AnalyticsIngest,
    /// The analytics worker is restarted when its resident memory passes
    /// this, MiB (`0`: no limit). The embedded engine has its own budget.
    pub worker_memory_limit_mb: u32,
    /// Path of `forge-analytics-worker`; defaults to the binary next to this one.
    pub worker_binary: Option<PathBuf>,
    /// Where the worker accepts agent spool uploads (mTLS, D-142).
    pub worker_agent_listen: SocketAddr,
    /// The URL agents upload to; default: the host of `agent_public_url`
    /// with the port of `worker_agent_listen`. Its host must be one of
    /// `agent_hostnames` (the worker's certificate names them).
    pub worker_agent_url: Option<String>,
    /// Spool files the worker imports at once, `MIN_UPLOADS` to
    /// `MAX_UPLOADS`; more get 429 at once. Higher values store more per
    /// second and use more network. Unset: `MAX_UPLOADS` for `duckdb`
    /// (more files per write batch, D-144), `MIN_UPLOADS` otherwise; see
    /// [`AnalyticsSettings::max_uploads`].
    pub worker_max_uploads: Option<u32>,
    pub spool: AnalyticsSpool,
    pub listener: AnalyticsListener,
    /// Read from `password_file` or the environment by `load`.
    #[serde(skip)]
    pub password: Option<String>,
}

impl AnalyticsSettings {
    /// Spool files the worker imports at once: `worker_max_uploads`, or the
    /// engine's default. DuckDB writes every file that waits as one batch,
    /// so more slots mean larger batches and no 429 bursts when many nodes
    /// upload at once; ClickHouse groups inserts itself.
    #[must_use]
    pub fn max_uploads(&self) -> u32 {
        use forge_analytics_proto::config::{MAX_UPLOADS, MIN_UPLOADS};
        self.worker_max_uploads.unwrap_or(if self.engine == AnalyticsEngine::Duckdb {
            MAX_UPLOADS
        } else {
            MIN_UPLOADS
        })
    }
}

impl Default for AnalyticsSettings {
    fn default() -> Self {
        Self {
            engine: AnalyticsEngine::Duckdb,
            url: None,
            name: None,
            password_file: None,
            retention: AnalyticsRetention::default(),
            embedded_port: 18123,
            embedded_memory_mb: 1024,
            duckdb_memory_mb: 256,
            embedded_binary: None,
            cpu_quota_vcpu: 0.0,
            removed_memory_limit_mb: None,
            min_free_disk_mb: 1024,
            search: AnalyticsSearch::default(),
            ingest: AnalyticsIngest::default(),
            worker_memory_limit_mb: 2048,
            worker_binary: None,
            // The installers write 3832 for new installs. The default stays 55132 so
            // an install whose forge.toml never named the port keeps it on update.
            worker_agent_listen: SocketAddr::from(([0, 0, 0, 0], 55132)),
            worker_agent_url: None,
            worker_max_uploads: None,
            spool: AnalyticsSpool::default(),
            listener: AnalyticsListener::default(),
            password: None,
        }
    }
}

/// `[analytics.spool]`: the node spool every agent keeps (D-142), sent to
/// nodes in heartbeat responses. `0` keeps the agent's default.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsSpool {
    /// Most disk the spool uses, MiB (default 512).
    pub max_mb: u64,
    /// Nothing is written below this much free disk, MiB (default 256).
    pub min_free_mb: u64,
    /// Files older than this are dropped, hours (default 72).
    pub max_age_hours: u64,
    /// A file is sealed at this size, KiB (default 4096) ...
    pub seal_kb: u64,
    /// ... or this long after its first row, seconds (default 10).
    pub seal_secs: u64,
    /// zstd level 1 to 3 (default 1).
    pub zstd_level: u32,
}

impl AnalyticsSpool {
    #[must_use]
    pub fn wire(&self) -> forge_proto::messages::SpoolTuning {
        const MIB: u64 = 1024 * 1024;
        forge_proto::messages::SpoolTuning {
            max_bytes: self.max_mb.saturating_mul(MIB),
            min_free_bytes: self.min_free_mb.saturating_mul(MIB),
            max_age_secs: self.max_age_hours.saturating_mul(3_600),
            seal_bytes: self.seal_kb.saturating_mul(1024),
            seal_secs: self.seal_secs,
            zstd_level: self.zstd_level,
        }
    }
}

/// `[analytics.listener]`: the local log listener on every node (D-142).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsListener {
    /// Largest request body, KiB (default 1024).
    pub max_body_kb: u64,
    /// Requests per second per key on addresses other than loopback (default 50).
    pub rate_per_sec: u32,
    /// Apply the rate cap on loopback too.
    pub rate_on_loopback: bool,
}

impl AnalyticsListener {
    #[must_use]
    pub fn wire(&self) -> forge_proto::messages::ListenerTuning {
        forge_proto::messages::ListenerTuning {
            max_body_bytes: self.max_body_kb.saturating_mul(1024),
            rate_per_sec: self.rate_per_sec,
            rate_on_loopback: self.rate_on_loopback,
            extra_address: String::new(),
        }
    }
}

/// `[analytics.search]`: limits for log searches (D-136). `0` keeps the
/// engine's default where noted.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsSearch {
    /// Searches running at once; more answer 503.
    pub max_concurrent: u32,
    /// Seconds one search may run.
    pub timeout_secs: u32,
    /// How far back a search may reach, days (`0`: no limit).
    pub max_lookback_days: u32,
    /// Threads per search (`0`: engine default).
    pub threads: u32,
    /// Memory per search, MiB (`0`: engine default).
    pub memory_mb: u32,
}

impl Default for AnalyticsSearch {
    fn default() -> Self {
        Self { max_concurrent: 8, timeout_secs: 20, max_lookback_days: 0, threads: 0, memory_mb: 0 }
    }
}

/// `[analytics.ingest]`: the log ingest queue (D-135, D-136).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsIngest {
    /// Bytes of log batches waiting to be stored before ingest answers 503, MiB.
    pub max_queued_mb: u32,
    /// Rows in one insert.
    pub max_batch_rows: u32,
    /// How long the writer waits for more batches before an insert, ms.
    pub flush_interval_ms: u32,
}

impl Default for AnalyticsIngest {
    fn default() -> Self {
        Self { max_queued_mb: 256, max_batch_rows: 20_000, flush_interval_ms: 100 }
    }
}

/// How long each analytics stream is kept.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AnalyticsRetention {
    /// Per-minute node metrics.
    pub node_metrics_days: u32,
    /// Per-minute top processes (default: `node_metrics_days`).
    pub top_processes_days: Option<u32>,
    /// Hourly node rollups (trends).
    pub node_rollup_days: u32,
    /// Service logs.
    pub app_logs_days: u32,
}

impl Default for AnalyticsRetention {
    fn default() -> Self {
        Self { node_metrics_days: 7, top_processes_days: None, node_rollup_days: 365, app_logs_days: 30 }
    }
}

/// Reads a password: the environment variable first, then the file.
pub(crate) fn read_password(env: &str, file: Option<&std::path::Path>) -> anyhow::Result<Option<String>> {
    if let Ok(v) = std::env::var(env) {
        return Ok(Some(v));
    }

    match file {
        Some(p) => {
            let raw = std::fs::read_to_string(p)
                .map_err(|e| anyhow::anyhow!("reading password file {}: {e}", p.display()))?;
            Ok(Some(raw.lines().next().unwrap_or_default().to_string()))
        }
        None => Ok(None),
    }
}

/// `base` (no database, no password) with `name` as the path and the
/// password filled in. Fails when `base` already carries a password.
pub fn compose_url(base: &str, name: &str, password: Option<&str>) -> anyhow::Result<String> {
    let mut u = url::Url::parse(base).map_err(|e| anyhow::anyhow!("invalid database url: {e}"))?;
    if u.password().is_some() {
        anyhow::bail!("put the database password in password_file or the environment, not in the url");
    }

    if let Some(p) = password {
        u.set_password(Some(p)).map_err(|()| anyhow::anyhow!("this url cannot carry a password"))?;
    }

    u.set_path(&format!("/{name}"));

    Ok(u.to_string())
}

/// `url` with any password replaced by `***`.
#[must_use]
pub fn redact_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut u) if u.password().is_some() => {
            let _ = u.set_password(Some("***"));
            u.to_string()
        }
        Ok(u) => u.to_string(),
        Err(_) => raw.to_string(),
    }
}

#[cfg(test)]
mod database_tests {
    use super::*;

    #[test]
    fn composes_name_and_password() {
        let u = compose_url("postgres://forge@db1:5432", "forge_op", Some("p@ss")).unwrap();
        assert_eq!(u, "postgres://forge:p%40ss@db1:5432/forge_op");
        assert_eq!(redact_url(&u), "postgres://forge:***@db1:5432/forge_op");
    }

    #[test]
    fn worker_max_uploads_defaults_per_engine_and_accepts_8_to_32() {
        let mut c = ServerConfig::default();
        assert_eq!(c.analytics.max_uploads(), 32, "duckdb");
        c.analytics.engine = AnalyticsEngine::Embedded;
        assert_eq!(c.analytics.max_uploads(), 8);

        for (n, ok) in [(7, false), (8, true), (32, true), (33, false)] {
            c.analytics.worker_max_uploads = Some(n);
            assert_eq!(c.validate().is_ok(), ok, "worker_max_uploads = {n}");
        }
    }

    /// D-167: `public_url` is optional, and when set it must be an address
    /// a client can open; trusting every address as a proxy is refused.
    #[test]
    fn public_url_is_optional_and_reachable_and_proxies_are_not_everyone() {
        let mut c = ServerConfig::default();
        assert!(c.public_url.is_none() && c.validate().is_ok(), "unset means auto");

        for (url, ok) in [
            ("https://forge.example.com", true),
            ("http://192.0.2.1:3880", true),
            ("http://[2001:db8::1]:3880", true),
            ("http://0.0.0.0:3880", false),
            ("http://[::]:3880", false),
            ("forge.example.com", false),
            ("https://forge.example.com/sub", false),
        ] {
            c.public_url = Some(url.into());
            assert_eq!(c.validate().is_ok(), ok, "{url}");
        }

        c.public_url = None;

        for (p, ok) in [("10.0.0.0/8", true), ("0.0.0.0/0", false), ("::/0", false), ("192.0.2.1", true)] {
            c.security.trusted_proxies = vec![p.into()];
            assert_eq!(c.validate().is_ok(), ok, "{p}");
        }
    }

    #[test]
    fn refuses_password_in_url() {
        assert!(compose_url("postgres://forge:secret@db1:5432", "forge_op", None).is_err());
    }

    #[test]
    fn names_and_defaults() {
        let mut c = ServerConfig::default();
        assert!(c.database_url().starts_with("sqlite:"));
        assert_eq!(c.analytics_name(), "forge_op_analytics");
        c.database.url = Some("postgres://forge@db1:5432".into());
        c.database.name = Some("ops".into());
        assert_eq!(c.database_url(), "postgres://forge@db1:5432/ops");
        assert_eq!(c.analytics_name(), "ops_analytics");
        c.analytics.engine = AnalyticsEngine::Postgres;
        assert_eq!(c.analytics_url().as_deref(), Some("postgres://forge@db1:5432/ops_analytics"));

        // The older one-line form wins.
        c.database_url = Some("sqlite:x.db".into());
        assert_eq!(c.database_url(), "sqlite:x.db");
    }

    #[test]
    fn parses_sections() {
        let c: ServerConfig = toml::from_str(
            "[database]\nurl = \"postgres://forge@h:5432\"\nname = \"f\"\n[analytics]\nengine = \"clickhouse\"\nurl = \"https://default@ch:8443\"\n[analytics.retention]\napp_logs_days = 14\n",
        )
        .unwrap();
        assert_eq!(c.analytics.engine, AnalyticsEngine::Clickhouse);
        assert_eq!(c.analytics.retention.app_logs_days, 14);
        assert_eq!(c.analytics_url().as_deref(), Some("https://default@ch:8443/f_analytics"));
    }
}
