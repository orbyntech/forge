//! A cluster's routing table (`GET /api/v1/clusters/{id}/routing`): per
//! endpoint, domain → edges → service (internal name) → upstream addresses,
//! with placement state.

use std::collections::HashMap;

use forge_catalog::ingress::{ClusterProfile, Target};
use forge_core::{ClusterId, ServiceId};
use serde_json::{Value, json};

use super::{Resolver, Routing};
use crate::IngressResult;

/// A cluster's routing table: every endpoint that shows in it, with its
/// edges and the upstreams each target resolves to, and whether the cluster
/// has an ingress profile.
pub async fn table(routing: &Routing, id: ClusterId) -> IngressResult<Value> {
    let cluster = routing.clusters.get_cluster(id).await?;
    let r = Resolver::new(routing).await?;
    let all_servers = routing.servers.list_servers(None).await?;
    let members: Vec<String> =
        all_servers.iter().filter(|s| s.cluster_id == Some(id)).map(|s| s.id.to_string()).collect();
    let servers: HashMap<String, String> =
        all_servers.into_iter().map(|s| (s.id.to_string(), s.display_name.clone().unwrap_or(s.hostname))).collect();

    // An unreadable or invalid profile shows as none: the table is still
    // worth showing.
    let profile = routing
        .profiles
        .get_cluster_profile(id)
        .await
        .ok()
        .flatten()
        .and_then(|rec| serde_json::from_value::<ClusterProfile>(rec.profile).ok())
        .and_then(|p| p.ingress)
        .is_some();
    let cid = id.to_string();
    let mut endpoints = Vec::new();

    for site in routing.sites.list_sites().await? {
        let Some(source) = endpoint_source(&site.config, &cid, &members) else { continue };
        if source == "edges" && site.workspace_id != cluster.workspace_id {
            continue;
        }

        let edge_ids: Vec<String> = serde_json::from_value(site.config["edges"].clone()).unwrap_or_default();
        let r = r.clone().for_edges(edge_ids);
        let edges: Vec<Value> = site.config["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|e| {
                json!({
                    "server_id": e,
                    "name": servers.get(e),
                    "address": r.address_of(e),
                    "status": site.edge_status[e]["status"],
                })
            })
            .collect();
        let mut targets = Vec::new();

        for (key, standby) in [("targets", false), ("standby_targets", true)] {
            let list: Vec<Target> = serde_json::from_value(site.config[key].clone()).unwrap_or_default();

            for t in list {
                let (label, internal) = match &t {
                    Target::App { service_id, .. } => match service_id.parse().ok() {
                        Some(a) => internal_name(routing, &r, a)
                            .await?
                            .map_or((service_id.clone(), None), |(n, i)| (n, Some(i))),
                        None => (service_id.clone(), None),
                    },
                    Target::Node { server_id, port } => {
                        (format!("{}:{port}", servers.get(server_id).cloned().unwrap_or_default()), None)
                    }
                    Target::External { address } => (address.clone(), None),
                    Target::Swarm { service, port, .. } => {
                        (format!("{} (swarm :{port})", service.clone().unwrap_or_else(|| "routing mesh".into())), None)
                    }
                };

                let ups = r.expand(routing, &t, standby).await.unwrap_or_default();

                // Nginx logs the address it connected to (`$upstream_addr`,
                // an IP): resolve names so the console can match traffic.
                let mut resolved = Vec::with_capacity(ups.len());

                for u in &ups {
                    let ips: Vec<String> = match tokio::time::timeout(
                        std::time::Duration::from_secs(2),
                        tokio::net::lookup_host(u.address.clone()),
                    )
                    .await
                    {
                        Ok(Ok(it)) => it.map(|a| a.to_string()).collect(),
                        _ => Vec::new(),
                    };

                    resolved.push(ips);
                }

                targets.push(json!({
                    "target": t,
                    "label": label,
                    "internal_name": internal,
                    "standby": standby,
                    "upstreams": ups.iter().zip(resolved).map(|(u, ips)| json!({
                        "address": u.address,
                        "resolved": ips,
                        "standby": u.standby,
                        "server_id": u.server_id,
                        "node": u.server_id.as_ref().and_then(|s| servers.get(s)),
                        "state": u.state,
                        "taken_out": u.held,
                    })).collect::<Vec<_>>(),
                }));
            }
        }

        endpoints.push(json!({
            "id": site.id,
            "name": site.name,
            "domains": site.config["spec"]["domains"],
            "tls": site.config["spec"]["tls"],
            "edges": edges,
            "targets": targets,
            "source": source,
            "linked": source == "profile",
        }));
    }

    Ok(json!({ "endpoints": endpoints, "profile": profile }))
}

/// `<app>.<environment>.<cluster domain>` when the cluster has a network.
/// `None` when the service is gone.
async fn internal_name(routing: &Routing, r: &Resolver, app: ServiceId) -> IngressResult<Option<(String, String)>> {
    let Some(a) = routing.services.get_service(app).await? else { return Ok(None) };
    let ns = routing.tenancy.get_environment(a.environment_id).await?;
    let name = match ns.cluster_id.and_then(|c| r.domains.get(&c)) {
        Some(d) => format!("{}.{}.{d}", a.name, ns.name),
        None => format!("{}.{}", a.name, ns.name),
    };

    Ok(Some((a.name, name)))
}

/// Why an endpoint shows in a cluster's routing table: `profile` when it is
/// linked to the cluster (`cluster_id`), `edges` when it is not linked to any
/// cluster but one of its explicit edges is a member of this one (F-11).
/// `None` when it belongs elsewhere.
fn endpoint_source(config: &Value, cluster: &str, members: &[String]) -> Option<&'static str> {
    match config["cluster_id"].as_str() {
        Some(c) if c == cluster => Some("profile"),
        Some(_) => None,
        None => config["edges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|e| members.iter().any(|m| m == e))
            .then_some("edges"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F-11: a site with explicit edges on this cluster's nodes shows up as
    /// `edges`; one linked to another cluster or on other nodes does not.
    #[test]
    fn edge_based_sites_belong_to_the_cluster_of_their_edges() {
        let members = vec!["lab-a".to_owned()];
        let linked = json!({ "cluster_id": "c1", "edges": ["lab-a"] });
        assert_eq!(endpoint_source(&linked, "c1", &members), Some("profile"));
        assert_eq!(endpoint_source(&linked, "c2", &members), None);
        let explicit = json!({ "cluster_id": null, "edges": ["deb-x", "lab-a"] });
        assert_eq!(endpoint_source(&explicit, "c1", &members), Some("edges"));
        let elsewhere = json!({ "edges": ["deb-x"] });
        assert_eq!(endpoint_source(&elsewhere, "c1", &members), None);
        assert_eq!(endpoint_source(&json!({}), "c1", &members), None);
    }
}
