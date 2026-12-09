//! The names every member's hosts block carries on the cluster network.

use std::collections::HashMap;

use forge_catalog::fabric::{FabricSpec, HostEntry, Lease, LeaseKind};
use forge_core::model::Server;
use forge_core::{ClusterId, ServiceId};

use super::FabricReconciler;

/// A DNS label from a free-form name (`Node_1` → `node-1`), or `None`; the
/// same rule as the fleet's names (D-084).
fn label(name: &str) -> Option<String> {
    forge_catalog::names::label_from(name)
}

impl FabricReconciler {
    /// Names on the cluster network: every node (`<host>.<domain>`) and every
    /// service with an active instance (`<app>.<environment>.<domain>`, one line
    /// per node running it).
    pub(super) async fn cluster_hosts(
        &self,
        cluster: ClusterId,
        spec: &FabricSpec,
        leases: &[Lease],
        members: &[Server],
    ) -> Option<Vec<HostEntry>> {
        let ip_of =
            |id: &str| leases.iter().find(|l| l.kind == LeaseKind::Node && l.owner == id).map(|l| l.cidr.first());

        // The same labels as the fleet's names (D-084), so a rename applies here too.
        let labels = match members.first() {
            Some(m) => {
                let ws = m.workspace_id;
                let all = self
                    .ports
                    .servers
                    .list_servers(Some(ws))
                    .await
                    .inspect_err(|e| tracing::warn!(error = %e, %cluster, "reading the nodes failed"))
                    .ok()?;
                let stored = crate::names::stored_labels(&*self.ports.servers, ws)
                    .await
                    .inspect_err(|e| tracing::warn!(error = %e, %cluster, "reading the node labels failed"))
                    .ok()?;
                crate::names::node_labels(&all.iter().collect::<Vec<_>>(), &stored)
            }
            None => HashMap::new(),
        };

        let mut out = Vec::new();

        for m in members {
            if let (Some(ip), Some(l)) = (ip_of(&m.id.to_string()), labels.get(&m.id)) {
                out.push(HostEntry { name: format!("{}.{}", l.label, spec.domain), ip });
            }
        }

        let instances = self
            .ports
            .services
            .list_all_instances(None)
            .await
            .inspect_err(|e| tracing::warn!(error = %e, %cluster, "reading the instances failed"))
            .ok()?;
        let mut apps: HashMap<ServiceId, Option<String>> = HashMap::new();

        for i in instances.iter().filter(|i| i.role != forge_core::model::InstanceRole::Standby) {
            let Some(ip) = ip_of(&i.server_id.to_string()) else { continue };

            if !members.iter().any(|m| m.id == i.server_id) {
                continue;
            }

            let name = match apps.get(&i.service_id) {
                Some(n) => n.clone(),
                None => {
                    // A service that is gone has no name; a failed read skips the pass.
                    let a = match self.ports.services.get_service(i.service_id).await {
                        Ok(a) => a,
                        Err(e) => {
                            tracing::warn!(error = %e, %cluster, "reading a service failed");

                            return None;
                        }
                    };

                    let n = match a {
                        Some(a) => {
                            let ns = self
                                .ports
                                .tenancy
                                .get_environment(a.environment_id)
                                .await
                                .inspect_err(|e| tracing::warn!(error = %e, %cluster, "reading an environment failed"))
                                .ok()?;
                            (ns.cluster_id == Some(cluster))
                                .then(|| Some(format!("{}.{}.{}", label(&a.name)?, label(&ns.name)?, spec.domain)))
                                .flatten()
                        }
                        None => None,
                    };

                    apps.insert(i.service_id, n.clone());
                    n
                }
            };

            if let Some(n) = name {
                out.push(HostEntry { name: n, ip });
            }
        }

        out.retain(|h| forge_catalog::fabric::valid_hostname(&h.name));
        out.sort_by(|a, b| a.name.cmp(&b.name).then(a.ip.cmp(&b.ip)));
        out.dedup();

        Some(out)
    }
}
