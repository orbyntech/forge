//! Validation and rendering of ingress profiles and Nginx settings.

use super::*;

pub(crate) fn valid_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
}

fn valid_cidr(s: &str, min: u8, max: u8) -> bool {
    let Some((ip, bits)) = s.split_once('/') else { return false };
    valid_ipv4(ip) && bits.parse::<u8>().is_ok_and(|b| (min..=max).contains(&b))
}

pub(super) fn valid_vip(s: &str) -> bool {
    valid_ipv4(s) || valid_cidr(s, 8, 32)
}

fn valid_iface(s: &str) -> bool {
    !s.is_empty() && s.len() <= 15 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

impl NginxSettings {
    /// Checks the settings before they are rendered.
    pub fn validate(&self) -> Result<(), String> {
        if !(64..=1_000_000).contains(&self.worker_connections) {
            return Err("worker connections: 64–1000000".into());
        }

        if self.keepalive_timeout_s > 3600 || self.proxy_read_timeout_s == 0 || self.proxy_read_timeout_s > 86_400 {
            return Err("timeouts out of range".into());
        }

        if self.client_max_body_mb == 0 || self.client_max_body_mb > 10_240 {
            return Err("max body size: 1–10240 MB".into());
        }

        if let Some(c) = self.real_ip_from.iter().find(|c| !valid_ipv4(c) && !valid_cidr(c, 0, 32)) {
            return Err(format!("trusted proxy `{c}` is not an IPv4 address or CIDR"));
        }

        if !matches!(self.access_log.as_str(), "combined" | "json" | "off") {
            return Err("access log: combined, json or off".into());
        }

        crate::sites::check_custom_block(&self.custom).map_err(|e| e.to_string())
    }

    /// `http {}` directives [`NginxSettings::render`] sets. Distributions set
    /// some of them in `nginx.conf` already (Debian: `gzip on`,
    /// `keepalive_timeout`), and nginx refuses duplicates.
    #[must_use]
    pub fn directives(&self) -> Vec<&'static str> {
        let rendered = self.render();
        [
            "keepalive_timeout",
            "proxy_read_timeout",
            "client_max_body_size",
            "server_tokens",
            "gzip",
            "gzip_proxied",
            "gzip_types",
            "access_log",
            "real_ip_header",
            "real_ip_recursive",
        ]
        .into_iter()
        .filter(|d| rendered.lines().any(|l| l.split_whitespace().next() == Some(d)))
        .collect()
    }

    /// `http {}`-level config shared by every site on the edge.
    #[must_use]
    pub fn render(&self) -> String {
        let mut o = String::from("# Managed by Orbyn Forge — cluster ingress profile. Edit it in the console.\n");
        o.push_str(&format!("keepalive_timeout {}s;\n", self.keepalive_timeout_s));
        o.push_str(&format!("proxy_read_timeout {}s;\n", self.proxy_read_timeout_s));
        o.push_str(&format!("client_max_body_size {}m;\n", self.client_max_body_mb));
        o.push_str(&format!("server_tokens {};\n", if self.server_tokens { "on" } else { "off" }));

        if self.gzip {
            o.push_str("gzip on;\ngzip_proxied any;\ngzip_types text/css application/javascript application/json image/svg+xml text/plain;\n");
        }

        if self.hsts {
            o.push_str("map $scheme $forge_hsts {\n    https \"max-age=31536000\";\n    default \"\";\n}\nadd_header Strict-Transport-Security $forge_hsts always;\n");
        }

        for c in &self.real_ip_from {
            o.push_str(&format!("set_real_ip_from {c};\n"));
        }

        if !self.real_ip_from.is_empty() {
            o.push_str("real_ip_header X-Forwarded-For;\nreal_ip_recursive on;\n");
        }

        if self.rate_limit > 0 {
            o.push_str(&format!("limit_req_zone $binary_remote_addr zone=forge_global:10m rate={}r/s;\nlimit_req zone=forge_global burst={} nodelay;\n", self.rate_limit, self.rate_limit * 2));
        }

        // Per-route throughput for the console (Ingress → Routing). Kept even
        // when the main access log is off; logrotate covers /var/log/nginx.
        o.push_str(TRAFFIC_LOG_CONF);

        match self.access_log.as_str() {
            // `access_log off` would cancel the traffic log too: point the
            // main log at /dev/null instead.
            "off" => o.push_str("access_log /dev/null;\n"),
            "json" => o.push_str(
                "log_format forge_json escape=json '{\"time\":\"$time_iso8601\",\"host\":\"$host\",\"remote\":\"$remote_addr\",\
                 \"request\":\"$request\",\"status\":$status,\"bytes\":$body_bytes_sent,\"upstream\":\"$upstream_addr\",\
                 \"rt\":$request_time}';\naccess_log /var/log/nginx/access.log forge_json;\n",
            ),
            _ => {}
        }

        if !self.custom.trim().is_empty() {
            o.push_str("# --- custom ---\n");
            o.push_str(self.custom.trim_end());
            o.push('\n');
        }

        o
    }
}

impl IngressSpec {
    /// Checks the spec before it is applied.
    pub fn validate(&self) -> Result<(), String> {
        self.nginx.validate()?;

        if self.edges.is_empty() {
            return Err("pick at least one edge node".into());
        }

        let mut seen = std::collections::HashSet::new();
        if self.edges.iter().any(|e| !seen.insert(&e.server_id)) {
            return Err("an edge node is listed twice".into());
        }

        match self.mode {
            IngressMode::Standalone if self.edges.len() != 1 => {
                return Err("standalone uses exactly one edge node".into());
            }
            IngressMode::ActiveStandby => {
                if self.edges.len() < 2 {
                    return Err("active-standby needs at least two edge nodes".into());
                }

                if self.edges.iter().filter(|e| e.role == EdgeRole::Primary).count() != 1 {
                    return Err("active-standby needs exactly one primary edge".into());
                }
            }
            IngressMode::ActiveActive if self.edges.len() < 2 => {
                return Err("active-active needs at least two edge nodes".into());
            }
            _ => {}
        }

        let bad_ip = |e: &&Edge| e.public_ip.as_deref().is_some_and(|i| i.parse::<std::net::IpAddr>().is_err());
        if let Some(e) = self.edges.iter().find(bad_ip) {
            return Err(format!("edge {}: invalid public IP", e.server_id));
        }

        if let Some(d) = &self.dns {
            if d.server_id.is_empty() {
                return Err("DNS: choose the PowerDNS node".into());
            }

            if !(30..=86_400).contains(&d.ttl) {
                return Err("DNS TTL: 30 s to 1 day".into());
            }

            if let Some(e) = self.edges.iter().find(|e| e.public_ip.is_none()) {
                return Err(format!("DNS: edge {} needs its public IP", e.server_id));
            }
        }

        if self.mode != IngressMode::Standalone && self.failover == Failover::Vrrp {
            let v = self.vrrp.as_ref().ok_or("VRRP failover needs a virtual IP and an interface")?;
            let need = if self.mode == IngressMode::ActiveStandby { 1 } else { self.edges.len() };
            if v.vips.len() != need {
                return Err(if need == 1 {
                    "active-standby uses exactly one virtual IP".into()
                } else {
                    format!("active-active with VRRP uses one virtual IP per edge ({need})")
                });
            }

            if let Some(ip) = v.vips.iter().find(|i| !valid_vip(i)) {
                return Err(format!("virtual IP `{ip}` is not a valid IPv4 address"));
            }

            if !valid_iface(&v.interface) {
                return Err("interface name is invalid".into());
            }

            if v.router_id == 0 || usize::from(v.router_id) + v.vips.len() > 256 {
                return Err("VRRP router id must be 1–255".into());
            }
        }

        Ok(())
    }

    /// Addresses DNS should list now. Standalone: its edge. Active-active:
    /// every healthy edge. Active-standby: the primary while healthy, else the
    /// first healthy backup. When nothing is healthy the records are left
    /// pointing at every edge (or the primary) rather than at nothing.
    #[must_use]
    pub fn dns_addresses(&self, healthy: impl Fn(&str) -> bool) -> Vec<String> {
        let ip = |e: &Edge| e.public_ip.clone();

        match self.mode {
            IngressMode::Standalone => self.edges.iter().take(1).filter_map(ip).collect(),
            IngressMode::ActiveActive => {
                let up: Vec<String> = self.edges.iter().filter(|e| healthy(&e.server_id)).filter_map(ip).collect();
                if up.is_empty() { self.edges.iter().filter_map(ip).collect() } else { up }
            }
            IngressMode::ActiveStandby => {
                let mut order: Vec<&Edge> = self.edges.iter().filter(|e| e.role == EdgeRole::Primary).collect();
                order.extend(self.edges.iter().filter(|e| e.role != EdgeRole::Primary));
                order
                    .iter()
                    .find(|e| healthy(&e.server_id))
                    .or_else(|| order.first())
                    .and_then(|e| ip(e))
                    .into_iter()
                    .collect()
            }
        }
    }

    /// Whether this profile runs keepalived.
    #[must_use]
    pub fn uses_vrrp(&self) -> bool {
        self.mode != IngressMode::Standalone && self.failover == Failover::Vrrp && self.vrrp.is_some()
    }

    /// keepalived config for edge `index`. `auth` is a per-cluster secret
    /// (first 8 characters are used, a VRRP limit).
    #[must_use]
    pub fn render_keepalived(&self, index: usize, auth: &str) -> Option<String> {
        let v = self.vrrp.as_ref().filter(|_| self.uses_vrrp())?;
        let edge = self.edges.get(index)?;
        let pass: String = auth.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
        let mut o = String::from(
            "# Managed by Orbyn Forge — cluster ingress profile.\nglobal_defs {\n    enable_script_security\n    script_user root\n}\n\
             vrrp_script chk_nginx {\n    script \"/usr/bin/pgrep -x nginx\"\n    interval 2\n    fall 2\n    rise 2\n}\n",
        );

        for (n, vip) in v.vips.iter().enumerate() {
            // Active-standby: the primary owns the VIP. Active-active: edge n owns VIP n,
            // the others back it up with descending priority.
            let owner = match self.mode {
                IngressMode::ActiveStandby => edge.role == EdgeRole::Primary,
                _ => n == index,
            };

            let distance = if self.mode == IngressMode::ActiveStandby {
                usize::from(!owner) + index
            } else {
                (index + self.edges.len() - n) % self.edges.len()
            };

            let prio = 150usize.saturating_sub(distance * 10).max(1);
            let vid = usize::from(v.router_id) + n;
            o.push_str(&format!(
                "vrrp_instance FORGE_VIP_{n} {{\n    state {state}\n    interface {iface}\n    virtual_router_id {vid}\n    priority {prio}\n\
                 \x20   advert_int 1\n    authentication {{\n        auth_type PASS\n        auth_pass {pass}\n    }}\n\
                 \x20   virtual_ipaddress {{\n        {vip}\n    }}\n    track_script {{\n        chk_nginx\n    }}\n}}\n",
                state = if owner { "MASTER" } else { "BACKUP" },
                iface = v.interface,
            ));
        }

        Some(o)
    }
}

impl ClusterProfile {
    /// Checks the profile before it is applied.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(i) = &self.ingress {
            i.validate()?;
        }

        Ok(())
    }
}
