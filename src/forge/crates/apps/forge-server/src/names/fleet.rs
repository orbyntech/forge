//! Building one workspace's fleet from the store, once per pass.

use super::*;

/// The suffix in use, read through the settings port and the config.
fn name_suffix(state: &crate::platform::Platform) -> NameSuffix {
    NameSuffix { settings: Arc::new(state.store.clone()), configured: state.config.names.suffix.clone() }
}

/// The suffix in use and where it comes from: the runtime setting, else the
/// config file, else `local`.
pub async fn suffix_with_source(state: &crate::platform::Platform) -> forge_core::DomainResult<(String, SuffixSource)> {
    name_suffix(state).with_source().await
}

/// The suffix in use.
pub async fn suffix(state: &crate::platform::Platform) -> forge_core::DomainResult<String> {
    name_suffix(state).get().await
}

/// Rows every workspace's lists are built from, loaded once per pass
/// (not once per workspace, and not one query per service).
pub(super) struct Shared {
    pub(super) suffix: String,
    pub(super) instances: Vec<ServiceInstance>,
    pub(super) apps: HashMap<ServiceId, Service>,
    /// The address in the stored facts, for nodes with no live connection.
    pub(super) stored_address: HashMap<ServerId, String>,
    /// Deployed stacks with their container rows.
    pub(super) stacks: Vec<StackNames>,
}

pub(super) async fn load_shared(state: &crate::platform::Platform, servers: &[Server]) -> Result<Shared, String> {
    let e = |e: forge_core::DomainError| e.to_string();
    let suffix = suffix(state).await.map_err(e)?;
    let instances = state.store.list_all_instances(None).await.map_err(e)?;
    let ids: Vec<ServiceId> = instances
        .iter()
        .filter(|i| i.role != forge_core::model::InstanceRole::Standby)
        .map(|i| i.service_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let apps = state.store.get_services(&ids).await.map_err(e)?.into_iter().map(|a| (a.id, a)).collect();

    // Connected nodes have a live address; the facts table (wide JSON rows)
    // is read only when some node has none.
    let stored_address = if servers.iter().any(|s| crate::facts::live_address(s.id).is_none()) {
        match state.store.all_facts().await {
            Ok(all) => {
                all.into_iter().filter_map(|(id, (f, _))| f["address"].as_str().map(|a| (id, a.to_owned()))).collect()
            }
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

    let stacks = load_stacks(state).await.map_err(e)?;

    Ok(Shared { suffix, instances, apps, stored_address, stacks })
}

/// Every deployed stack with the container ports of its compose services
/// and its nodes' container rows. One revision read per deployed stack.
async fn load_stacks(state: &crate::platform::Platform) -> forge_core::DomainResult<Vec<StackNames>> {
    use forge_core::stacks::StackRepository;

    let mut out = Vec::new();

    for st in state.store.list_stacks(None).await?.into_iter().filter(|s| s.deployed_revision > 0) {
        let Some(rev) = state.store.get_revision(st.id, st.deployed_revision).await? else { continue };

        // A stored revision that no longer parses names nothing; its deploy
        // already failed on the same text.
        let tree = match crate::stacks::parse_compose(&rev.content) {
            Ok(t) => t,
            Err(err) => {
                tracing::debug!(stack = %st.id, error = %err, "deployed revision does not parse; no names");
                continue;
            }
        };

        let services = tree.get("services").and_then(serde_json::Value::as_object).cloned().unwrap_or_default();
        let ports = services.iter().filter_map(|(k, v)| Some((k.clone(), first_container_port(v)?))).collect();
        let mut rows = Vec::new();

        for node in state.store.list_nodes(st.id).await? {
            // Rows are what the agent reported; a malformed one is skipped.
            let list: Vec<serde_json::Value> = node.state.as_array().cloned().unwrap_or_default();
            rows.extend(list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).map(|r| (node.server_id, r)));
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
pub async fn fleet(state: &crate::platform::Platform, ws: WorkspaceId) -> Result<Fleet, String> {
    let servers = state.store.list_servers(Some(ws)).await.map_err(|e| e.to_string())?;
    let shared = load_shared(state, &servers).await?;

    build_fleet(state, ws, servers, &shared).await
}

/// One workspace's fleet from its servers and the rows of this pass.
pub(super) async fn build_fleet(
    state: &crate::platform::Platform,
    ws: WorkspaceId,
    mut servers: Vec<Server>,
    shared: &Shared,
) -> Result<Fleet, String> {
    let e = |e: forge_core::DomainError| e.to_string();
    let suffix = shared.suffix.clone();

    // A revoked node has no name (its stored label stays taken, so it is
    // never handed to another node by accident).
    servers.retain(|s| s.status != AgentStatus::Revoked);
    let stored = stored_labels(state, ws).await?;
    let refs: Vec<&Server> = servers.iter().collect();
    let labels = node_labels(&refs, &stored);

    // Keep each new node's derived label from now on. A clash with a label
    // stored meanwhile is retried on the next pass.
    for (id, l) in labels.iter().filter(|(id, _)| !stored.contains_key(*id)) {
        if let Err(err) = state.store.claim_node_label(*id, ws, &l.label, state.clock.now()).await {
            tracing::debug!(server = %id, error = %err, "storing a derived node label failed; will retry");
        }
    }

    let clusters = cluster_labels(&state.store.list_clusters(ws).await.map_err(e)?);
    let address = |id: ServerId| -> Option<IpAddr> {
        crate::facts::live_address(id)
            .or_else(|| shared.stored_address.get(&id).cloned())
            .and_then(|a| a.parse::<IpAddr>().ok())
            .map(|a| a.to_canonical())
            .filter(|a| !a.is_unspecified() && !a.is_multicast())
    };
    let cluster_of: HashMap<ServerId, Option<ClusterId>> = servers.iter().map(|s| (s.id, s.cluster_id)).collect();

    // Mesh addresses of nodes in applied fabrics.
    let mut mesh: HashMap<ServerId, Ipv4Addr> = HashMap::new();

    for f in state.store.list_fabrics(Some(ws)).await.map_err(e)? {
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

    // Services: active instances of the workspace's services.
    let environments: HashMap<_, _> =
        state.store.list_environments(ws, None).await.map_err(e)?.into_iter().map(|n| (n.id, n)).collect();

    for i in shared.instances.iter().filter(|i| i.role != forge_core::model::InstanceRole::Standby) {
        let Some(cluster_id) = cluster_of.get(&i.server_id).copied() else { continue };
        let Some(app) = shared.apps.get(&i.service_id) else { continue };
        let Some(ns) = environments.get(&app.environment_id) else { continue };
        let (Some(a), Some(n)) = (label_from(&app.name), label_from(&ns.name)) else { continue };
        let Some(full) = name(&[&a, &n], ns.cluster_id) else { continue };
        let ports = app
            .spec
            .get("ports")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .filter_map(published_port)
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

    let subnets = fabric_subnets(&state.store.list_fabrics(Some(ws)).await.map_err(e)?);

    Ok(Fleet { suffix, servers, labels, rows, clusters, subnets })
}
