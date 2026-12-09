//! One pass over a cluster: bring each due member to the plan.

use std::collections::{BTreeMap, HashMap};

use forge_catalog::fabric::{
    FabricMode, FabricOp, FabricSpec, HostEntry, Lease, LeaseKind, MESH_MTU, MeshNode, interface_name, plan_mesh,
};
use forge_core::ClusterId;
use forge_core::model::{AgentStatus, Server};
use forge_core::node_jobs::AppliedBy;
use forge_proto::messages::RefusalCode;
use serde_json::{Value, json};

use super::FabricReconciler;
use super::exec::{Answer, StepError};
use super::node_state::{
    NETWORK_FAILED, NETWORK_OK, NETWORK_UNSUPPORTED, NETWORK_WAITING_BLOCK, NodeState, RECHECK_MS, backoff_ms,
    docker_changed, due, fnv, node_states,
};

/// What every member's step in one pass is planned from.
struct Plan<'a> {
    by: &'a AppliedBy,
    spec: &'a FabricSpec,
    iface: &'a str,
    leases: &'a [Lease],
    members: &'a [Server],
    hosts: &'a [HostEntry],
    states: &'a BTreeMap<String, NodeState>,
}

impl FabricReconciler {
    /// One pass over a cluster's nodes. Returns whether it learned a new key, in
    /// which case nodes planned without that key are due again right away.
    pub(super) async fn pass(&self, cluster: ClusterId) -> bool {
        let Ok(Some(rec)) = self.ports.fabrics.get_fabric(cluster).await else { return false };
        let Ok(spec) = serde_json::from_value::<FabricSpec>(rec.spec.clone()) else { return false };

        let Some(by) = rec.status.get("applied_by").cloned().and_then(|v| serde_json::from_value::<AppliedBy>(v).ok())
        else {
            return false; // never applied: planning only
        };

        if spec.mode != FabricMode::Mesh {
            return false; // a stored routed network waits for the next Apply network
        }

        let leases: Vec<Lease> = serde_json::from_value(rec.leases.clone()).unwrap_or_default();
        let Ok(all) = self.ports.servers.list_servers(None).await else { return false };

        // A revoked node is no peer any more: the others drop it on this pass.
        let members: Vec<Server> =
            all.into_iter().filter(|s| s.cluster_id == Some(cluster) && s.status != AgentStatus::Revoked).collect();
        let iface = interface_name(&cluster.to_string());
        let now = self.ports.clock.now().0;

        let Some(hosts) = self.cluster_hosts(cluster, &spec, &leases, &members).await else {
            return false; // logged; a partial hosts block would drop names from every node
        };

        let docker_facts = self.docker_versions().await;

        let swarm = match self.ports.clusters.get_cluster(cluster).await {
            Ok(c) => c.mode == forge_core::model::ClusterMode::Swarm,
            Err(e) => {
                tracing::warn!(error = %e, %cluster, "reading the cluster failed; skipping this pass");
                return false;
            }
        };

        let mut learned = false;

        for node in &members {
            let id = node.id.to_string();

            // Fresh state each time: earlier nodes may have reported keys.
            let Ok(Some(cur)) = self.ports.fabrics.get_fabric(cluster).await else { return learned };
            let states = node_states(&cur.status);
            let mut ns = states
                .get(&id)
                .cloned()
                .unwrap_or_else(|| NodeState { state: "pending".into(), ..NodeState::default() });

            let docker_fact = docker_facts.get(&node.id).map(String::as_str);

            if node.status != AgentStatus::Online || !(due(&ns, &states, now) || docker_changed(&ns, docker_fact)) {
                continue;
            }

            let had_key = ns.public_key.is_some();

            let plan = Plan {
                by: &by,
                spec: &spec,
                iface: &iface,
                leases: &leases,
                members: &members,
                hosts: &hosts,
                states: &states,
            };
            let result = self.converge(&plan, node, &mut ns).await;

            // Swarm clusters keep the fabric for their data path but have no
            // container network (conversion removed it); Windows nodes neither.
            // A network failure is recorded on the network fields only: the
            // WireGuard part stays in sync and other nodes keep their reach.
            if result.is_ok() && !swarm && !node.os.to_lowercase().starts_with("win") {
                let block = leases.iter().find(|l| l.kind == LeaseKind::Block && l.owner == id).map(|l| l.cidr);

                if let Err(e) = self.ensure_network(&by, &iface, block, node, &mut ns).await {
                    tracing::info!(%cluster, node = %id, error = %e, "container network failed; retried on the repair pass");
                    ns.step = None;
                    ns.network = Some(NETWORK_FAILED.into());
                    ns.network_error = Some(e.to_string());
                }
            }

            match result {
                Ok(()) => {
                    ns.attempts = 0;
                    ns.error = None;
                    ns.next_at = now + RECHECK_MS;
                    ns.checked_at = now;
                }
                Err(e) => {
                    ns.attempts += 1;
                    ns.state = if ns.attempts >= 8 { "failed".into() } else { "retrying".into() };
                    ns.error = Some(e.to_string());
                    ns.next_at = now + backoff_ms(ns.attempts);
                    tracing::info!(%cluster, node = %id, attempts = ns.attempts, "fabric step failed; will retry");
                }
            }

            learned |= !had_key && ns.public_key.is_some();
            self.save_node(cluster, &id, &ns).await;
        }

        learned
    }

    /// One member's WireGuard steps: key, then the mesh config.
    async fn converge(&self, plan: &Plan<'_>, node: &Server, ns: &mut NodeState) -> Result<(), StepError> {
        let Plan { by, spec, iface, leases, members, hosts, states } = *plan;
        let id = node.id.to_string();

        if ns.public_key.is_none() {
            ns.step = Some("install".into());
            self.exec(by, node, FabricOp::Install).await?;
            ns.step = Some("key".into());
            let out = self.exec(by, node, FabricOp::Key { iface: iface.to_owned() }).await?;
            let key = out.get("public_key").and_then(Value::as_str).ok_or(StepError::NoKey)?;
            forge_catalog::fabric::valid_key(key).map_err(StepError::Plan)?;
            ns.public_key = Some(key.to_owned());
        }

        // Plan with every key known so far (this node's included).
        let lease =
            |kind: LeaseKind, owner: &str| leases.iter().find(|l| l.kind == kind && l.owner == owner).map(|l| l.cidr);
        let mut mesh = Vec::new();

        for m in members {
            let mid = m.id.to_string();

            let (Some(ip), Some(block)) = (lease(LeaseKind::Node, &mid), lease(LeaseKind::Block, &mid)) else {
                continue;
            };

            let public_key =
                if mid == id { ns.public_key.clone() } else { states.get(&mid).and_then(|s| s.public_key.clone()) };
            mesh.push(MeshNode {
                id: mid.clone(),
                address: self.ports.addresses.of(m).await,
                endpoint: spec.endpoints.get(&mid).cloned(),
                public_key,
                mesh_ip: ip,
                block,
                can_relay: !m.os.to_lowercase().starts_with("win"),
            });
        }

        let missing_keys = mesh.iter().filter(|m| m.id != id && m.public_key.is_none()).map(|m| m.id.clone()).collect();
        let (mut config, unreachable) = plan_mesh(spec, iface, &mesh, &id).map_err(StepError::Plan)?;
        config.hosts = hosts.to_vec();
        let hash = fnv(&serde_json::to_string(&config).map_err(|e| StepError::Plan(e.to_string()))?);
        ns.step = Some("apply".into());
        self.exec(by, node, FabricOp::Apply { config: Box::new(config.clone()) }).await?;
        ns.applied = Some(hash);
        ns.relay = config.forward;
        ns.step = None;
        ns.state = if unreachable.is_empty() { "ok".into() } else { "waiting".into() };
        ns.unreachable = unreachable;
        ns.missing_keys = missing_keys;

        Ok(())
    }

    /// Every node's `docker_version` fact. Unreadable facts count as unknown:
    /// the 10-minute repair pass still retries the network.
    async fn docker_versions(&self) -> HashMap<forge_core::ServerId, String> {
        let all = match self.ports.facts.all_facts().await {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!(error = %e, "reading node facts failed; Docker upgrades are noticed on the repair pass");
                return HashMap::new();
            }
        };

        all.into_iter().filter_map(|(id, (f, _))| Some((id, f.get("docker_version")?.as_str()?.to_owned()))).collect()
    }

    /// Runs `NetworkEnsure` after the WireGuard part is in sync. An old or
    /// missing Docker marks the network `unsupported` without failing the node,
    /// so it is not retried with back-off; any other error is a node failure.
    async fn ensure_network(
        &self,
        by: &AppliedBy,
        iface: &str,
        block: Option<forge_catalog::fabric::Cidr>,
        node: &Server,
        ns: &mut NodeState,
    ) -> Result<(), StepError> {
        let Some(subnet) = block else {
            tracing::warn!(node = %node.id, "no instance block leased; the container network waits");
            ns.network = Some(NETWORK_WAITING_BLOCK.into());
            ns.network_error = None;

            return Ok(());
        };

        ns.step = Some("network".into());
        let op = FabricOp::NetworkEnsure { iface: iface.to_owned(), subnet, mtu: MESH_MTU };
        let answer = self.exec_coded(by, node, op).await?;
        ns.step = None;

        match answer {
            Answer::Done(out) => {
                ns.network = Some(NETWORK_OK.into());
                ns.network_error = None;
                ns.docker_version = out.get("docker_version").and_then(Value::as_str).map(str::to_owned);
            }
            Answer::Refused { code, message } if RefusalCode::parse(&code) == Some(RefusalCode::Unsupported) => {
                ns.network = Some(NETWORK_UNSUPPORTED.into());
                ns.network_error = Some(message);
                ns.docker_version = self.docker_versions().await.remove(&node.id);
            }
            Answer::Refused { message, .. } => return Err(StepError::Refused(message)),
        }

        Ok(())
    }

    /// Update one node's state without clobbering other fields written meanwhile.
    async fn save_node(&self, cluster: ClusterId, node: &str, ns: &NodeState) {
        let Ok(Some(mut rec)) = self.ports.fabrics.get_fabric(cluster).await else { return };
        if !rec.status.is_object() {
            rec.status = json!({});
        }

        if rec.status.get("nodes").is_none_or(|n| !n.is_object()) {
            rec.status["nodes"] = json!({});
        }

        rec.status["nodes"][node] = serde_json::to_value(ns).unwrap_or(Value::Null);

        if let Err(e) = self.ports.fabrics.put_fabric(&rec).await {
            tracing::warn!(error = %e, %cluster, "saving fabric node state failed");
        }
    }
}
