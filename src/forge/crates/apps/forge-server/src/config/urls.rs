//! Addresses and paths derived from the configuration.

use std::path::PathBuf;

use forge_telemetry::analytics_engine::AnalyticsEngine;

use super::*;

impl ServerConfig {
    /// Connection URL of the operational database. Contains the password
    /// when one is configured: never log it (use [`Self::database_display`]).
    #[must_use]
    pub fn database_url(&self) -> String {
        if let Some(u) = &self.database_url {
            return u.clone();
        }

        if let Some(base) = &self.database.url {
            // `load` validated it, so composing cannot fail here.
            if let Ok(u) = compose_url(base, self.database_name(), self.database.password.as_deref()) {
                return u;
            }
        }

        format!("sqlite:{}?mode=rwc", self.data_dir.join("forge.db").display().to_string().replace('\\', "/"))
    }

    /// The operational database name on a database server.
    #[must_use]
    pub fn database_name(&self) -> &str {
        self.database.name.as_deref().unwrap_or(DEFAULT_DB_NAME)
    }

    /// The analytics database name (default: operational name + `_analytics`).
    #[must_use]
    pub fn analytics_name(&self) -> String {
        self.analytics.name.clone().unwrap_or_else(|| format!("{}{ANALYTICS_DB_SUFFIX}", self.database_name()))
    }

    /// Connection URL of the analytics database (for `clickhouse` and
    /// `postgres`); `None` when the engine has no server address. Contains
    /// the password: never log it.
    #[must_use]
    pub fn analytics_url(&self) -> Option<String> {
        let base = self.analytics.url.as_deref().or(match self.analytics.engine {
            // Postgres analytics defaults to the operational server.
            AnalyticsEngine::Postgres => self.database.url.as_deref(),
            _ => None,
        })?;
        let pw = self.analytics.password.as_deref().or(match (self.analytics.engine, &self.analytics.url) {
            (AnalyticsEngine::Postgres, None) => self.database.password.as_deref(),
            _ => None,
        });

        compose_url(base, &self.analytics_name(), pw).ok()
    }

    /// The operational database without its password, for messages.
    #[must_use]
    pub fn database_display(&self) -> String {
        redact_url(&self.database_url())
    }

    /// The console URL for background node work (SSH bootstrap, agent
    /// update downloads): `node_public_url`, else `public_url`, else
    /// [`DEFAULT_PUBLIC_URL`]. Request-time links use the request's address.
    #[must_use]
    pub fn node_forge_url(&self) -> &str {
        self.node_public_url.as_deref().or(self.public_url.as_deref()).unwrap_or(DEFAULT_PUBLIC_URL)
    }

    #[must_use]
    pub fn node_agent_url(&self) -> &str {
        &self.agent_public_url
    }

    /// The port agents upload spool files to on the host of their own
    /// server URL (D-167); `None` when `[analytics] worker_agent_url` names
    /// another address, which agents then use as given.
    #[must_use]
    pub fn worker_agent_port(&self) -> Option<u16> {
        self.analytics.worker_agent_url.is_none().then(|| self.analytics.worker_agent_listen.port())
    }

    /// The URL agents upload spool files to (D-142): `[analytics]
    /// worker_agent_url`, else the agent URL's host with the worker's port.
    #[must_use]
    pub fn worker_agent_url(&self) -> String {
        if let Some(u) = &self.analytics.worker_agent_url {
            return u.clone();
        }

        let port = self.analytics.worker_agent_listen.port();
        let rest = self.agent_public_url.strip_prefix("https://").unwrap_or(&self.agent_public_url);
        let authority = rest.split('/').next().unwrap_or_default();
        let host = match authority.rsplit_once(':') {
            Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && (!h.ends_with(']') || h.starts_with('[')) => h,
            _ => authority,
        };

        format!("https://{host}:{port}")
    }

    /// The key that signs the audit log.
    #[must_use]
    pub fn audit_key_path(&self) -> PathBuf {
        self.data_dir.join("keys/audit.key")
    }

    #[must_use]
    pub fn agent_dist_dir(&self) -> PathBuf {
        // A release package keeps the agent binaries in `dist/` next to the server.
        self.agent_dist_dir.clone().unwrap_or_else(|| {
            let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("dist")));
            match beside {
                Some(d) if d.join("SHA256SUMS").is_file() => d,
                _ => self.data_dir.join("dist"),
            }
        })
    }

    /// Path of `forge-analytics-worker`: `[analytics] worker_binary`, else
    /// next to this executable.
    #[must_use]
    pub fn analytics_worker_path(&self) -> PathBuf {
        self.analytics.worker_binary.clone().unwrap_or_else(|| {
            let exe = if cfg!(windows) { "forge-analytics-worker.exe" } else { "forge-analytics-worker" };
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join(exe)))
                .unwrap_or_else(|| PathBuf::from(exe))
        })
    }

    #[must_use]
    pub fn plugin_runner_path(&self) -> PathBuf {
        self.plugin_runner.clone().unwrap_or_else(|| {
            let exe = if cfg!(windows) { "forge-plugin-runner.exe" } else { "forge-plugin-runner" };
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join(exe)))
                .unwrap_or_else(|| PathBuf::from(exe))
        })
    }
}

/// `http://localhost:8090`, `http://127.0.0.1`, `http://[::1]:8080` → true.
#[must_use]
pub fn is_loopback_url(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }

    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };

    let host = host.to_ascii_lowercase();

    host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod dev_tests {
    use super::*;

    #[test]
    fn dev_skip_mfa_only_on_loopback() {
        for ok in ["http://localhost:8090", "http://127.0.0.1", "http://[::1]:8080/x", "http://forge.localhost"] {
            assert!(is_loopback_url(ok), "{ok}");
        }

        for bad in [
            "https://forge.example.com",
            "http://10.0.0.5:8080",
            "http://localhost@evil.com",
            "http://localhost.evil.com",
        ] {
            assert!(!is_loopback_url(bad), "{bad}");
        }
    }
}
