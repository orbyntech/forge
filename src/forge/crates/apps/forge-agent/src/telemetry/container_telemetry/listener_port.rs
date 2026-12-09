//! Opening the log listener's port to containers on the bridge gateway.

use std::time::Instant;

use serde::Deserialize;

use super::collector::{Collector, FIREWALL_RECHECK, QUICK};

impl Collector {
    /// Lets containers reach the log listener on the bridge gateway when
    /// the host's INPUT chain would refuse them. Checked again every
    /// [`FIREWALL_RECHECK`], so a firewall reload that dropped the rule
    /// is repaired; a failure is logged once per gateway.
    pub(super) async fn open_listener_port(&self, gateway: Option<std::net::IpAddr>) {
        let Some(std::net::IpAddr::V4(gw)) = gateway else { return };
        let last = self.with(|s| s.opened_for);

        if last.is_some_and(|(at_gw, at)| at_gw == gateway && at.elapsed() < FIREWALL_RECHECK) {
            return;
        }

        let Some(bridge) = crate::apps::docker_ops::bridge().await.filter(|b| b.gateway == gw) else { return };
        let first = last.is_none_or(|(at_gw, _)| at_gw != gateway);

        // The Seq/OTLP listener, and the syslog and GELF receivers (D-188).
        let ports = [
            ("tcp", crate::telemetry::log_listener::PORT),
            ("tcp", crate::telemetry::node_receivers::SYSLOG_PORT),
            ("udp", crate::telemetry::node_receivers::SYSLOG_PORT),
            ("tcp", crate::telemetry::node_receivers::GELF_PORT),
            ("udp", crate::telemetry::node_receivers::GELF_PORT),
        ];

        for (proto, port) in ports {
            match crate::fabric::host_firewall::allow_to(&bridge, proto, port).await {
                Ok(true) => {
                    tracing::info!(%gw, proto, port, "opened a node log port to containers in the host firewall")
                }
                Ok(false) => {}
                Err(e) if first => {
                    tracing::warn!(%gw, proto, port, error = %e, "could not open a node log port to containers")
                }
                Err(_) => {}
            }
        }

        self.with(|s| s.opened_for = Some((gateway, Instant::now())));
    }

    /// The default bridge network's gateway, read from the engine.
    /// Only private addresses are reported: the listener must never
    /// bind a public one.
    pub(super) async fn bridge_gateway(&self) -> Option<std::net::IpAddr> {
        #[derive(Deserialize)]
        struct Network {
            #[serde(rename = "IPAM")]
            ipam: Ipam,
        }
        #[derive(Deserialize)]
        struct Ipam {
            #[serde(rename = "Config", default)]
            config: Option<Vec<IpamConfig>>,
        }
        #[derive(Deserialize)]
        struct IpamConfig {
            #[serde(rename = "Gateway", default)]
            gateway: String,
        }
        let (status, body) = crate::docker::call_at(&self.socket, "GET", "/networks/bridge", None, QUICK).await.ok()?;

        if status != 200 {
            return None;
        }

        let n: Network = serde_json::from_slice(&body).ok()?;

        n.ipam
            .config
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c.gateway.parse::<std::net::IpAddr>().ok())
            .find(|ip| matches!(ip, std::net::IpAddr::V4(v4) if v4.is_private()))
    }
}
