//! Loading and validating the configuration.

use super::*;

impl ServerConfig {
    /// Loads `path` if it exists, then applies `FORGE_*` environment overrides.
    pub fn load(path: Option<&std::path::Path>) -> anyhow::Result<Self> {
        let mut cfg: Self = match path {
            Some(p) if p.exists() => toml::from_str(&std::fs::read_to_string(p)?)?,
            Some(p) => anyhow::bail!("config file {} not found", p.display()),
            None => Self::default(),
        };

        if let Ok(v) = std::env::var("FORGE_DATA_DIR") {
            cfg.data_dir = v.into();
        }

        if let Ok(v) = std::env::var("FORGE_DATABASE_URL") {
            cfg.database_url = Some(v);
        }

        cfg.database.password = read_password("FORGE_DATABASE_PASSWORD", cfg.database.password_file.as_deref())?;
        cfg.analytics.password = read_password("FORGE_ANALYTICS_PASSWORD", cfg.analytics.password_file.as_deref())?;

        if let Some(base) = &cfg.database.url {
            compose_url(base, cfg.database_name(), None)?;
        }

        if let Some(base) = &cfg.analytics.url {
            compose_url(base, &cfg.analytics_name(), None)?;
        }

        if let Ok(v) = std::env::var("FORGE_API_LISTEN") {
            cfg.api_listen = v.parse()?;
        }

        if let Ok(v) = std::env::var("FORGE_AGENT_LISTEN") {
            cfg.agent_listen = v.parse()?;
        }

        if let Ok(v) = std::env::var("FORGE_PUBLIC_URL") {
            cfg.public_url = Some(v).filter(|v| !v.trim().is_empty());
        }

        if let Ok(v) = std::env::var("FORGE_COOKIE_SECURE") {
            cfg.cookie_secure = v != "false" && v != "0";
        }

        if let Ok(v) = std::env::var("FORGE_MCP_ENABLED") {
            cfg.mcp.enabled = v == "true" || v == "1";
        }

        if let Ok(v) = std::env::var("FORGE_MCP_MAX_MODE") {
            cfg.mcp.max_mode = forge_core::model::AgentMode::parse(&v)
                .ok_or_else(|| anyhow::anyhow!("FORGE_MCP_MAX_MODE: read_only, ask or auto"))?;
        }

        if let Ok(v) = std::env::var("FORGE_SFTP_LISTEN") {
            cfg.sftp.listen = v.parse().map_err(|e| anyhow::anyhow!("FORGE_SFTP_LISTEN: {e}"))?;
            cfg.sftp.enabled = true;
        }

        if let Ok(v) = std::env::var("FORGE_NAMES_SUFFIX") {
            cfg.names.suffix = v;
        }

        if let Ok(v) = std::env::var("FORGE_AUDIT_CHECKPOINT_DIR") {
            cfg.audit.checkpoint_dir = (!v.trim().is_empty()).then(|| v.trim().into());
        }

        if let Ok(v) = std::env::var("FORGE_ENVIRONMENT") {
            cfg.environment = v.parse()?;
        }

        if let Ok(v) = std::env::var("FORGE_DEV_SKIP_MFA") {
            cfg.dev_skip_mfa = v == "true" || v == "1";
        }

        if let Ok(v) = std::env::var("FORGE_REQUIRE_MFA") {
            cfg.security.require_mfa = !matches!(v.trim(), "false" | "0" | "off" | "no");
        }

        if let Ok(v) = std::env::var("FORGE_ALLOW_ELEVATED_TOKENS") {
            cfg.security.allow_elevated_tokens = !matches!(v.trim(), "false" | "0" | "off" | "no");
        }

        if let Ok(v) = std::env::var("FORGE_LOGIN_CHALLENGE") {
            cfg.security.login_challenge = !matches!(v.trim(), "false" | "0" | "off" | "no");
        }

        if let Ok(v) = std::env::var("FORGE_CAPTCHA_AFTER_FAILURES") {
            cfg.security.captcha_after_failures =
                v.trim().parse().map_err(|e| anyhow::anyhow!("FORGE_CAPTCHA_AFTER_FAILURES: {e}"))?;
        }

        if cfg.dev_skip_mfa {
            tracing::warn!("dev_skip_mfa is deprecated: use [security] require_mfa = false (`forge-server mfa off`)");
            cfg.security.require_mfa = false;
        }

        if cfg.storage_allow_loopback.is_some() {
            tracing::warn!("storage_allow_loopback is ignored: Object Storage was removed (D-180)");
        }

        let enroll = cfg.security.rate_limit.enroll_per_minute;
        if enroll > super::settings::DEFAULT_ENROLL_PER_MINUTE {
            tracing::warn!(
                enroll_per_minute = enroll,
                "[security.rate_limit] enroll_per_minute is above the default of {}: enrollment tokens can be guessed faster",
                super::settings::DEFAULT_ENROLL_PER_MINUTE
            );
        }

        if cfg.remote_access.is_some() {
            tracing::warn!("[remote_access] is ignored: WireGuard remote access was replaced by port tunnels (D-100)");
        }

        cfg.config_path = path.map(std::path::Path::to_path_buf);
        cfg.validate()?;

        for hint in cfg.hints() {
            tracing::warn!("{}", hint.message());
        }

        Ok(cfg)
    }

    /// Rejects unsafe combinations.
    pub fn validate(&self) -> anyhow::Result<()> {
        let limit = self.analytics.worker_memory_limit_mb;
        if limit != 0 && limit < 128 {
            anyhow::bail!("[analytics] worker_memory_limit_mb must be 0 (no limit) or at least 128");
        }

        if self.analytics.spool.zstd_level > 3 {
            anyhow::bail!("[analytics.spool] zstd_level must be 0 (default) or 1 to 3");
        }

        let (min_up, max_up) = (forge_analytics_proto::config::MIN_UPLOADS, forge_analytics_proto::config::MAX_UPLOADS);
        if !(min_up..=max_up).contains(&self.analytics.max_uploads()) {
            anyhow::bail!("[analytics] worker_max_uploads must be {min_up} to {max_up}");
        }

        if !(1..=365).contains(&self.security.refresh_token_days) {
            anyhow::bail!("[security] refresh_token_days must be 1 to 365");
        }

        if self.security.privileged_approval_days > 3650 {
            anyhow::bail!("[security] privileged_approval_days must be 0 (no limit) to 3650");
        }

        if let Some(u) = &self.public_url {
            check_reachable_url(u).map_err(|e| anyhow::anyhow!("public_url: {e}"))?;
        }

        for p in &self.security.trusted_proxies {
            let net = p
                .parse::<crate::client_addr::TrustedNet>()
                .map_err(|e| anyhow::anyhow!("[security] trusted_proxies: {e}"))?;

            // Trusting everyone would let any client set X-Forwarded-*.
            if net.prefix() == 0 {
                anyhow::bail!("[security] trusted_proxies: `{p}` trusts every address; list your proxies");
            }
        }

        let a = &self.security.access;

        for (key, list) in [
            ("allow", &a.allow),
            ("deny", &a.deny),
            ("webhooks_allow", &a.webhooks_allow),
            ("nodes_allow", &a.nodes_allow),
        ] {
            for n in list {
                n.parse::<crate::client_addr::TrustedNet>()
                    .map_err(|e| anyhow::anyhow!("[security.access] {key}: {e}"))?;
            }
        }

        let r = &self.security.rate_limit;
        if r.enabled && r.per_ip_per_minute < 60 {
            anyhow::bail!("[security.rate_limit] per_ip_per_minute is at least 60");
        }

        if r.enroll_per_minute < super::settings::MIN_ENROLL_PER_MINUTE {
            anyhow::bail!(
                "[security.rate_limit] enroll_per_minute is at least {}",
                super::settings::MIN_ENROLL_PER_MINUTE
            );
        }

        // Never lock out the machine itself: with an allow list, loopback
        // and the trusted proxies must be in it.
        if !a.allow.is_empty() {
            let lists = self.access_lists();

            for must in ["127.0.0.1", "::1"].into_iter().map(str::to_owned).chain(self.security.trusted_proxies.clone())
            {
                let ip = must.split('/').next().unwrap_or(&must);
                if let Ok(ip) = ip.parse()
                    && !lists.permits(ip, "/")
                {
                    anyhow::bail!("[security.access] allow must include {must} (loopback and trusted proxies)");
                }
            }
        }

        forge_catalog::names::check_suffix(&self.names.suffix).map_err(|e| anyhow::anyhow!("[names] suffix: {e}"))?;

        if !(1..=10_000).contains(&self.alerts.max_rules_per_workspace) {
            anyhow::bail!("[alerts] max_rules_per_workspace must be 1 to 10000");
        }

        let a = &self.alerts;
        if !(1..=20).contains(&a.delivery_attempts) {
            anyhow::bail!("[alerts] delivery_attempts must be 1 to 20");
        }

        if !(1..=3600).contains(&a.delivery_retry_base_secs)
            || !(a.delivery_retry_base_secs..=86_400).contains(&a.delivery_retry_max_secs)
        {
            anyhow::bail!(
                "[alerts] delivery_retry_base_secs must be 1 to 3600, and delivery_retry_max_secs from it to 86400"
            );
        }

        if !(100..=3_600_000).contains(&a.evaluate_interval_ms) || !(100..=3_600_000).contains(&a.deliver_interval_ms) {
            anyhow::bail!("[alerts] evaluate_interval_ms and deliver_interval_ms must be 100 to 3600000");
        }

        if !(1..=300).contains(&self.container_shell_open_secs) {
            anyhow::bail!("container_shell_open_secs must be 1 to 300");
        }

        if !(1..=3650).contains(&self.audit.command_days) {
            anyhow::bail!("[audit] command_days must be 1 to 3650");
        }

        let k = &self.agent_tls;
        if k.rotate_days > 3650 || k.grace_days > 365 || (k.rotate_days > 0 && k.grace_days >= k.rotate_days) {
            anyhow::bail!(
                "[agent_tls] rotate_days must be 0 to 3650 and grace_days 0 to 365, less than rotate_days when it is set"
            );
        }

        let t = &self.tunnels;
        if t.max_per_user == 0 || t.max_connections_per_node == 0 || t.max_connections == 0 {
            anyhow::bail!("[tunnels] limits must be at least 1");
        }

        if !(60..=86_400).contains(&t.idle_timeout_secs) {
            anyhow::bail!("[tunnels] idle_timeout_secs must be 60 to 86400");
        }

        if !(1..=168).contains(&t.max_lifetime_hours) {
            anyhow::bail!("[tunnels] max_lifetime_hours must be 1 to 168");
        }

        if !(1..=t.max_lifetime_hours).contains(&t.default_lifetime_hours) {
            anyhow::bail!("[tunnels] default_lifetime_hours must be 1 to max_lifetime_hours");
        }

        Ok(())
    }

    /// `[security.access]`, parsed (checked by [`Self::validate`]).
    #[must_use]
    pub fn access_lists(&self) -> crate::net_access::Lists {
        let parse = |v: &[String]| v.iter().filter_map(|p| p.parse().ok()).collect();
        let a = &self.security.access;

        crate::net_access::Lists {
            allow: parse(&a.allow),
            deny: parse(&a.deny),
            webhooks_allow: parse(&a.webhooks_allow),
            nodes_allow: parse(&a.nodes_allow),
        }
    }

    /// `[security] trusted_proxies`, parsed (checked by [`Self::validate`]).
    #[must_use]
    pub fn trusted_proxies(&self) -> Vec<crate::client_addr::TrustedNet> {
        self.security.trusted_proxies.iter().filter_map(|p| p.parse().ok()).collect()
    }

    /// Whether elevated tokens may run MFA-guarded actions (D-097).
    #[must_use]
    pub fn elevated_tokens_allowed(&self) -> bool {
        self.security.allow_elevated_tokens
    }

    /// Whether `forge.toml` and the environment ask MFA-guarded actions for
    /// a verified second factor. The operator's choice per installation, in
    /// any environment (D-064). A running server applies
    /// `forge_identity::mfa_policy::MfaPolicy`, where the runtime setting
    /// overrides this value (D-285); read that one.
    #[must_use]
    pub fn configured_mfa_required(&self) -> bool {
        self.security.require_mfa && !self.dev_skip_mfa
    }
}
