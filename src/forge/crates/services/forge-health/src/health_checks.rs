//! A service's health checks as the health API reads and checks them
//! (D-085): the current results per node, warnings about the checks and the
//! fleet rule for probe targets.

use std::collections::HashSet;
use std::sync::Arc;

use forge_catalog::health::{FieldError, HealthPolicy, Purpose};
use forge_core::model::Service;
use forge_core::observation::ObservationQuery;
use forge_core::ports::{FabricRepository, ServerRepository, ServiceRepository};
use forge_core::{Clock, DomainResult, EnvironmentId};
use serde::Serialize;
use serde_json::Value;

use crate::app_health_status::InstanceHealth;
use crate::unpublished_ports::unpublished_ports;

/// Something the operator should know about the checks.
#[derive(Debug, Serialize)]
pub struct HealthWarning {
    /// `ambiguous_listen_port`: another app on the node declares the same
    /// port, so the default TCP check is off there. `unpublished_port`: a
    /// check asks a port of the node the container does not publish.
    pub code: &'static str,
    /// The node it is about; `None`: every node of the service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_id: Option<forge_core::ServerId>,
    pub message: String,
}

/// The health checks of services: results, warnings and policy checks.
#[derive(Debug, Clone)]
pub struct HealthChecks {
    /// Services and their placements.
    pub services: Arc<dyn ServiceRepository>,
    /// The check results nodes reported.
    pub observations: Arc<dyn ObservationQuery>,
    /// Node names, which probes may not target.
    pub servers: Arc<dyn ServerRepository>,
    /// Fabric addresses, which probes may not target.
    pub fabrics: Arc<dyn FabricRepository>,
    /// The time results are judged fresh at.
    pub clock: Arc<dyn Clock>,
}

impl HealthChecks {
    /// The services of an environment, or all.
    pub async fn services(&self, environment: Option<EnvironmentId>) -> DomainResult<Vec<Service>> {
        self.services.list_services(environment).await
    }

    /// The nodes `app` is placed on.
    pub async fn placements(&self, app: &Service) -> DomainResult<Vec<forge_core::ServerId>> {
        Ok(self.services.list_instances(app.id).await?.iter().map(|i| i.server_id).collect())
    }

    /// `app`'s current results per node under `policy`.
    pub async fn instances(&self, app: &Service, policy: &HealthPolicy) -> DomainResult<Vec<InstanceHealth>> {
        crate::app_health_status::instances(
            self.observations.as_ref(),
            self.services.as_ref(),
            self.clock.now(),
            app,
            policy,
        )
        .await
    }

    /// What the operator should know about `app`'s checks under `policy`.
    pub async fn warnings(&self, app: &Service, policy: &HealthPolicy) -> DomainResult<Vec<HealthWarning>> {
        let mut out = self.shared_ports(app).await?;

        if app.runtime == forge_core::model::Runtime::Container {
            out.extend(unpublished_ports(&app.spec, policy).into_iter().map(|message| HealthWarning {
                code: "unpublished_port",
                server_id: None,
                message,
            }));
        }

        Ok(out)
    }

    /// Apps on the same node that declare the same listening port (D-085): the
    /// default TCP check is off there, and nothing may be wired to that port.
    async fn shared_ports(&self, app: &Service) -> DomainResult<Vec<HealthWarning>> {
        let Some(port) = app.spec.get("listen_port").and_then(Value::as_u64) else { return Ok(Vec::new()) };

        if app.runtime != forge_core::model::Runtime::Systemd {
            return Ok(Vec::new());
        }

        let mine: Vec<forge_core::ServerId> =
            self.services.list_instances(app.id).await?.iter().map(|i| i.server_id).collect();
        let mut out = Vec::new();
        let all = self.services.list_all_instances(None).await?;

        for server in mine {
            let mut others = Vec::new();

            for i in all.iter().filter(|i| i.server_id == server && i.service_id != app.id) {
                if let Some(o) = self.services.get_service(i.service_id).await?
                    && o.runtime == forge_core::model::Runtime::Systemd
                    && o.spec.get("listen_port").and_then(Value::as_u64) == Some(port)
                {
                    others.push(o.name);
                }
            }

            if !others.is_empty() {
                others.sort();
                out.push(HealthWarning {
                    code: "ambiguous_listen_port",
                    server_id: Some(server),
                    message: format!(
                        "port {port} is also declared by {} on this node; the default TCP check is off there",
                        others.join(", ")
                    ),
                });
            }
        }

        Ok(out)
    }

    /// Host names and fabric addresses of every node: probes may not target them.
    /// A failed read is an error: an empty set would let a probe through.
    async fn fleet_targets(&self) -> DomainResult<HashSet<String>> {
        let mut out = HashSet::new();

        for s in self.servers.list_servers(None).await? {
            out.insert(s.hostname.to_ascii_lowercase());

            if let Some(d) = s.display_name {
                out.insert(d.to_ascii_lowercase());
            }
        }

        for f in self.fabrics.list_fabrics(None).await? {
            for lease in f.leases.as_array().into_iter().flatten() {
                if let Some(ip) = lease.get("cidr").and_then(Value::as_str).and_then(|c| c.split('/').next()) {
                    out.insert(ip.to_owned());
                }
            }
        }

        Ok(out)
    }

    /// Catalog validation plus the fleet rule.
    pub async fn check(&self, p: &HealthPolicy) -> DomainResult<Vec<FieldError>> {
        let mut errs = p.validate();
        let fleet = self.fleet_targets().await?;

        for (purpose, list) in
            [(Purpose::Startup, &p.startup), (Purpose::Readiness, &p.readiness), (Purpose::Liveness, &p.liveness)]
        {
            for (i, c) in list.iter().enumerate() {
                let Some(host) = c.probe.remote_host() else { continue };
                let h = host.trim_end_matches('.').to_ascii_lowercase();

                // `::ffff:<node-ip>` and NAT64 forms compare as the node's IPv4.
                let h = h.parse::<std::net::IpAddr>().map_or(h, |ip| forge_catalog::health::canonical(ip).to_string());
                let short = h.strip_suffix(".local").unwrap_or(&h);
                if fleet.contains(&h) || fleet.contains(short) {
                    errs.push(FieldError {
                        field: format!("{}[{i}].probe.host", purpose.as_str()),
                        message: "another node of the fleet can't be probed from here".into(),
                    });
                }
            }
        }

        Ok(errs)
    }
}
