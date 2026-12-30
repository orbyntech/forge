//! The cluster ingress profile model: modes, edges, DNS, health, Nginx and VRRP settings.

use serde::{Deserialize, Serialize};

/// Global Nginx settings file on the edges.
pub const GLOBAL_CONF: &str = "/etc/nginx/conf.d/forge-global.conf";
/// keepalived config file on the edges.
pub const KEEPALIVED_CONF: &str = "/etc/keepalived/keepalived.conf";

/// How many edges serve and how they share traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IngressMode {
    #[default]
    Standalone,
    ActiveStandby,
    ActiveActive,
}

/// How clients find the edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Failover {
    /// keepalived VRRP moves virtual IPs between edges (same L2 network).
    Vrrp,
    /// DNS records list (or are swapped to) the healthy edges. The default:
    /// it works for edges on public IPs in different networks.
    #[default]
    Dns,
}

/// An edge's role in an active-standby pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EdgeRole {
    #[default]
    Primary,
    Backup,
}

/// One ingress edge node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub server_id: String,
    #[serde(default)]
    pub role: EdgeRole,
    /// The address clients reach this edge on (published in DNS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_ip: Option<String>,
}

/// DNS records Forge keeps for the cluster's endpoints, on a PowerDNS node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IngressDns {
    /// PowerDNS node holding the zones.
    pub server_id: String,
    /// Record TTL in seconds; low values make failover quicker.
    #[serde(default = "dns_ttl")]
    pub ttl: u32,
    /// Health-check the edges and move records off failed ones.
    #[serde(default = "yes")]
    pub auto_failover: bool,
}

const fn dns_ttl() -> u32 {
    60
}
const fn yes() -> bool {
    true
}

/// Consecutive results needed to change an edge's health (no flapping).
pub const HEALTH_THRESHOLD: u32 = 3;

/// Health of one edge as seen by the control plane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeHealth {
    pub healthy: bool,
    /// Consecutive results that disagree with `healthy`.
    #[serde(default)]
    pub streak: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    /// When `healthy` last changed (epoch ms).
    #[serde(default)]
    pub since: i64,
}

impl Default for EdgeHealth {
    fn default() -> Self {
        Self { healthy: true, streak: 0, last_error: None, since: 0 }
    }
}

impl EdgeHealth {
    /// Records one check; returns `true` when the edge's health flipped.
    pub fn observe(&mut self, ok: bool, error: Option<String>, now_ms: i64) -> bool {
        if !ok {
            self.last_error = error;
        }

        if ok == self.healthy {
            self.streak = 0;

            if ok {
                self.last_error = None;
            }

            return false;
        }

        self.streak += 1;

        if self.streak >= HEALTH_THRESHOLD {
            self.healthy = ok;
            self.streak = 0;
            self.since = now_ms;

            if ok {
                self.last_error = None;
            }

            return true;
        }

        false
    }
}

/// Global Nginx tuning, written once per edge (`http {}` level).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NginxSettings {
    pub worker_connections: u32,
    pub keepalive_timeout_s: u32,
    pub proxy_read_timeout_s: u32,
    pub client_max_body_mb: u32,
    pub gzip: bool,
    pub server_tokens: bool,
    /// Whether new endpoints of the cluster start with HSTS. Each endpoint's
    /// own setting decides (D-357); agents before 0.1.14 also added the
    /// header to endpoints without it.
    pub hsts: bool,
    /// Trust `X-Forwarded-For` / PROXY protocol from these CIDRs (an L4 balancer in front).
    pub real_ip_from: Vec<String>,
    /// Global requests/s per client IP (0 = off). Sites can add their own.
    pub rate_limit: u32,
    /// `access_log` format: `combined`, `json` or `off`.
    pub access_log: String,
    /// Free directives included at `http {}` level (checked with `nginx -t`).
    pub custom: String,
}

impl Default for NginxSettings {
    fn default() -> Self {
        Self {
            worker_connections: 4096,
            keepalive_timeout_s: 65,
            proxy_read_timeout_s: 300,
            client_max_body_mb: 25,
            gzip: true,
            server_tokens: false,
            hsts: true,
            real_ip_from: Vec::new(),
            rate_limit: 0,
            access_log: "combined".into(),
            custom: String::new(),
        }
    }
}

/// VRRP (keepalived) settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vrrp {
    /// Virtual IPs (`a.b.c.d` or `a.b.c.d/nn`). Active-standby uses one;
    /// active-active one per edge.
    pub vips: Vec<String>,
    /// Interface carrying the VIP (`eth0`).
    pub interface: String,
    /// VRRP router id base (1–255); one per VIP, counting up.
    pub router_id: u8,
}

/// The ingress layout of a cluster: mode, edges and failover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IngressSpec {
    pub mode: IngressMode,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub failover: Failover,
    #[serde(default)]
    pub vrrp: Option<Vrrp>,
    #[serde(default)]
    pub nginx: NginxSettings,
    /// Forge-managed DNS records for the endpoints (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns: Option<IngressDns>,
}

/// A cluster's profile. Profiles saved before the orchestrator was removed
/// also carry `orchestrator` and `network`; those keys are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ClusterProfile {
    #[serde(default)]
    pub ingress: Option<IngressSpec>,
}
