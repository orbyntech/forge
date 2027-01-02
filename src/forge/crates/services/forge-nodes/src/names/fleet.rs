//! Building one workspace's fleet from the store, once per pass.

use forge_catalog::names::PublishedPort;
use forge_core::deploy::{SlotRecord, port_on};
use forge_core::model::{InstanceRole, InstanceStatus};

use super::*;

/// Rows every workspace's lists are built from, loaded once per pass
/// (not once per workspace, and not one query per service).
pub(super) struct Shared {
    pub(super) suffix: String,
    pub(super) instances: Vec<ServiceInstance>,
    pub(super) apps: HashMap<ServiceId, Service>,
    /// The copies of rolled out services, which have ports of their own.
    pub(super) slots: HashMap<ServiceId, Vec<SlotRecord>>,
    /// The address in the stored facts, for nodes with no live connection.
    pub(super) stored_address: HashMap<ServerId, String>,
    /// Deployed stacks with their container rows.
    pub(super) stacks: Vec<StackNames>,
}

impl Names {
    pub(super) async fn load_shared(&self, servers: &[Server]) -> DomainResult<Shared> {
        let suffix = self.suffix.get().await?;
        let instances = self.ports.services.list_all_instances(None).await?;
        let ids: Vec<ServiceId> = instances
            .iter()
            .filter(|i| i.role != InstanceRole::Standby)
            .map(|i| i.service_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let apps = self.ports.services.get_services(&ids).await?.into_iter().map(|a| (a.id, a)).collect();

        let mut slots: HashMap<ServiceId, Vec<SlotRecord>> = HashMap::new();

        for s in self.ports.deploys.list_slots_of(&ids).await? {
            slots.entry(s.service_id).or_default().push(s);
        }

        // Connected nodes have a live address; the facts table (wide JSON rows)
        // is read only when some node has none.
        let stored_address = if servers.iter().any(|s| (self.ports.live_address)(s.id).is_none()) {
            match self.ports.facts.all_facts().await {
                Ok(all) => all
                    .into_iter()
                    .filter_map(|(id, (f, _))| f["address"].as_str().map(|a| (id, a.to_owned())))
                    .collect(),
                Err(err) => {
                    // Only offline nodes lose their address until the next pass;
                    // the rest of the list is still correct.
                    tracing::warn!(error = %err, "reading facts for local names failed");
                    HashMap::new()
                }
            }
        } else {
            HashMap::new()
        };

        let stacks = self.load_stacks().await?;

        Ok(Shared { suffix, instances, apps, slots, stored_address, stacks })
    }

    /// Every deployed stack with the container ports of its compose services
    /// and its nodes' container rows. One revision read per deployed stack.
    async fn load_stacks(&self) -> DomainResult<Vec<StackNames>> {
        let mut out = Vec::new();

        for st in self.ports.stacks.list_stacks(None).await?.into_iter().filter(|s| s.deployed_revision > 0) {
            let Some(rev) = self.ports.stacks.get_revision(st.id, st.deployed_revision).await? else { continue };

            // A stored revision that no longer parses names nothing; its deploy
            // already failed on the same text.
            let services = match self.ports.compose.services(&rev.content) {
                Ok(t) => t,
                Err(err) => {
                    tracing::debug!(stack = %st.id, error = %err, "deployed revision does not parse; no names");
                    continue;
                }
            };

            let ports = services.iter().filter_map(|(k, v)| Some((k.clone(), first_container_port(v)?))).collect();
            let mut rows = Vec::new();

            for node in self.ports.stacks.list_nodes(st.id).await? {
                // Rows are what the agent reported; a malformed one is skipped.
                let list: Vec<serde_json::Value> = node.state.as_array().cloned().unwrap_or_default();
                rows.extend(
                    list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).map(|r| (node.server_id, r)),
                );
            }

            out.push(StackNames {
                workspace_id: st.workspace_id,
                environment_id: st.environment_id,
                stack: st.name,
                ports,
                rows,
            });
        }

        Ok(out)
    }

    /// Builds one workspace's fleet.
    pub async fn fleet(&self, ws: WorkspaceId) -> DomainResult<Fleet> {
        let servers = self.ports.servers.list_servers(Some(ws)).await?;
        let shared = self.load_shared(&servers).await?;

        self.build_fleet(ws, servers, &shared).await
    }

    /// One workspace's fleet from its servers and the rows of this pass.
    pub(super) async fn build_fleet(
        &self,
        ws: WorkspaceId,
        mut servers: Vec<Server>,
        shared: &Shared,
    ) -> DomainResult<Fleet> {
        let suffix = shared.suffix.clone();

        // A revoked node has no name (its stored label stays taken, so it is
        // never handed to another node by accident).
        servers.retain(|s| s.status != AgentStatus::Revoked);
        let stored = stored_labels(&*self.ports.servers, ws).await?;
        let refs: Vec<&Server> = servers.iter().collect();
        let labels = node_labels(&refs, &stored);

        // Keep each new node's derived label from now on. A clash with a label
        // stored meanwhile is retried on the next pass.
        for (id, l) in labels.iter().filter(|(id, _)| !stored.contains_key(*id)) {
            if let Err(err) = self.ports.servers.claim_node_label(*id, ws, &l.label, self.ports.clock.now()).await {
                tracing::debug!(server = %id, error = %err, "storing a derived node label failed; will retry");
            }
        }

        let clusters = cluster_labels(&self.ports.clusters.list_clusters(ws).await?);
        let address = |id: ServerId| -> Option<IpAddr> {
            (self.ports.live_address)(id)
                .or_else(|| shared.stored_address.get(&id).cloned())
                .and_then(|a| a.parse::<IpAddr>().ok())
                .map(|a| a.to_canonical())
                .filter(|a| !a.is_unspecified() && !a.is_multicast())
        };
        let cluster_of: HashMap<ServerId, Option<ClusterId>> = servers.iter().map(|s| (s.id, s.cluster_id)).collect();

        // Mesh addresses of nodes in applied fabrics.
        let mut mesh: HashMap<ServerId, Ipv4Addr> = HashMap::new();

        for f in self.ports.fabrics.list_fabrics(Some(ws)).await? {
            let leases: Vec<Lease> = serde_json::from_value(f.leases.clone()).unwrap_or_default();

            for l in leases.iter().filter(|l| l.kind == LeaseKind::Node) {
                let Ok(id) = l.owner.parse::<ServerId>() else { continue };
                if cluster_of.get(&id).copied().flatten() == Some(f.cluster_id) {
                    mesh.entry(id).or_insert_with(|| l.cidr.first());
                }
            }
        }

        let name = |labels: &[&str], cluster: Option<ClusterId>| -> Option<String> {
            let mut parts: Vec<&str> = labels.to_vec();
            let cl = cluster.and_then(|c| clusters.get(&c));
            if let Some(c) = cl {
                parts.push(c);
            }

            parts.push(&suffix);
            let n = parts.join(".");
            forge_catalog::names::valid_dns_name(&n).then_some(n)
        };
        let mut rows = Vec::new();

        for s in &servers {
            let Some(l) = labels.get(&s.id) else { continue };
            if let Some(n) = name(&[&l.label], s.cluster_id) {
                rows.push(NameRow {
                    name: n,
                    kind: KIND_NODE,
                    server_id: s.id,
                    node: l.label.clone(),
                    cluster_id: s.cluster_id,
                    address: address(s.id),
                    mesh_address: mesh.get(&s.id).copied(),
                    app: None,
                    ports: Vec::new(),
                    srv: None,
                });
            }
        }

        // Services: active instances of the workspace's services. One that
        // was only placed runs nothing yet, so its node gets no name.
        let environments: HashMap<_, _> =
            self.ports.tenancy.list_environments(ws, None).await?.into_iter().map(|n| (n.id, n)).collect();

        for i in
            shared.instances.iter().filter(|i| i.role != InstanceRole::Standby && i.status != InstanceStatus::Pending)
        {
            let Some(cluster_id) = cluster_of.get(&i.server_id).copied() else { continue };
            let Some(app) = shared.apps.get(&i.service_id) else { continue };
            let Some(ns) = environments.get(&app.environment_id) else { continue };
            let (Some(a), Some(n)) = (label_from(&app.name), label_from(&ns.name)) else { continue };
            let Some(full) = name(&[&a, &n], ns.cluster_id) else { continue };
            let slots = shared.slots.get(&app.id).map_or(&[][..], Vec::as_slice);
            let ports = app
                .spec
                .get("ports")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .filter_map(published_port)
                .map(|p| PublishedPort { port: port_on(slots, i.server_id, p.port), ..p })
                .collect();
            rows.push(NameRow {
                name: full,
                kind: KIND_SERVICE,
                server_id: i.server_id,
                node: labels.get(&i.server_id).map(|l| l.label.clone()).unwrap_or_default(),
                // The service's address follows its node's fabric.
                cluster_id,
                address: address(i.server_id),
                mesh_address: mesh.get(&i.server_id).copied(),
                app: Some(format!("{}/{}", ns.name, app.name)),
                ports,
                srv: None,
            });
        }

        // Stacks: every running container on the cluster network.
        let node_label = |id: ServerId| labels.get(&id).map(|l| l.label.clone()).unwrap_or_default();

        for st in shared.stacks.iter().filter(|s| s.workspace_id == ws) {
            let Some(ns) = environments.get(&st.environment_id) else { continue };
            let Some(env) = label_from(&ns.name) else { continue };
            let l = StackLabels { environment: &env, cluster: ns.cluster_id };
            rows.extend(stack_rows(st, &l, &node_label, &name));
        }

        resolve_clashes(&mut rows);
        rows.sort_by(|a, b| a.name.cmp(&b.name).then(a.node.cmp(&b.node)).then(a.mesh_address.cmp(&b.mesh_address)));
        rows.dedup_by(|a, b| a.name == b.name && a.mesh_address == b.mesh_address && a.address == b.address);

        let subnets = fabric_subnets(&self.ports.fabrics.list_fabrics(Some(ws)).await?);

        Ok(Fleet { suffix, servers, labels, rows, clusters, subnets })
    }
}
