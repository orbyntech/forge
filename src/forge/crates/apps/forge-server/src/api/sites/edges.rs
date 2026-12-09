//! Applying a site on its edges and keeping upstreams current.

use std::time::Duration;

use forge_catalog::SiteSpec;
use forge_catalog::ingress::Target;
use forge_core::ServerId;
use forge_core::model::Site;
use forge_core::ports::{ServerRepository, SiteRepository};
use serde_json::{Value, json};

use crate::api::areas::IngressArea;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_command::{NodeCommand, SiteCommand};

use super::*;

pub(crate) async fn on_edges(
    state: &IngressArea,
    caller: &Caller,
    site: &mut Site,
    action: SiteCommand,
    (spec, edges): (SiteSpec, Vec<ServerId>),
) -> ApiResult<Vec<Value>> {
    let attach = action == SiteCommand::Apply && spec.tls == forge_catalog::sites::Tls::Uploaded;
    let site_id = site.id.clone();
    let mut results = Vec::new();

    for (e, spec) in per_edge(state, &spec, &edges).await? {
        let r = submit_and_wait(
            state,
            caller.principal(),
            caller.ctx(),
            e,
            NodeCommand::Site { action, spec: Box::new(spec) },
            Duration::from_secs(150),
            Some(EndpointFlow { site: site_id.clone(), attach_certificate: attach }),
        )
        .await?;

        let status = match (action, r["status"].as_str()) {
            (_, Some("failed")) => "failed",
            (SiteCommand::Apply, Some("succeeded")) => "applied",
            (SiteCommand::Remove, Some("succeeded")) => "removed",
            _ => "pending",
        };

        site.edge_status[e.to_string()] =
            json!({ "status": status, "error": r["error"], "job_id": r["job_id"], "updated_at": state.clock.now().0 });
        results.push(json!({ "server_id": e, "result": r }));
    }

    site.updated_at = state.clock.now();
    state.store.put_site(site).await?;

    Ok(results)
}

/// Re-resolves typed targets so the upstreams follow where services run now
/// (placements move after a deploy or a failover), for the default rule and
/// every path rule.
pub(crate) async fn refresh_upstreams(state: &IngressArea, site: &mut Site) -> ApiResult<()> {
    // Rows written by Forge always hold valid target lists; a missing list is empty.
    let targets: Vec<Target> = serde_json::from_value(site.config["targets"].clone()).unwrap_or_default();
    let standby: Vec<Target> = serde_json::from_value(site.config["standby_targets"].clone()).unwrap_or_default();
    let mut spec = spec_of(site)?;
    let typed_rules = spec.rules.iter().any(|r| !r.targets.is_empty() || !r.standby_targets.is_empty());
    if targets.is_empty() && standby.is_empty() && !typed_rules {
        return Ok(());
    }

    let edges: Vec<String> = serde_json::from_value(site.config["edges"].clone()).unwrap_or_default();
    let r = forge_ingress::routing::Resolver::new(&state.routing).await?.for_edges(edges);

    if !targets.is_empty() || !standby.is_empty() {
        let resolved = r.resolve(&state.routing, &targets, &standby).await?;
        spec.upstreams = resolved.active;
        spec.standby = resolved.standby;

        // Weights only while a rollout shifts traffic (#73).
        spec.weights = resolved.weights;
    }

    for rule in &mut spec.rules {
        if !rule.targets.is_empty() || !rule.standby_targets.is_empty() {
            let (active, standby) = r.upstreams(&state.routing, &rule.targets, &rule.standby_targets).await?;
            rule.upstreams = active;
            rule.standby = standby;
        }
    }

    spec.validate().map_err(ApiError::bad_request)?;
    site.config["spec"] = serde_json::to_value(&spec).map_err(forge_core::DomainError::internal)?;

    Ok(())
}

/// Re-applies every endpoint that routes to `app` (#73), so the edges follow
/// a rollout: new copies in, drained copies out, canary weights. Each runs
/// as whoever applied the endpoint last (as certificate renewals do), and
/// each edge tests the configuration before it reloads. An endpoint never
/// applied is left alone. Returns the names of the endpoints applied.
pub(crate) async fn reapply_for_app(
    state: &IngressArea,
    app: forge_core::ServiceId,
) -> forge_core::DomainResult<Vec<String>> {
    use forge_core::DomainError;
    let sites = state.store.list_sites().await?;
    let mut done = Vec::new();

    for mut site in sites.into_iter().filter(|s| crate::deploy::site_targets(&s.config, app)) {
        let Some(by) = site
            .edge_status
            .get("_applied_by")
            .cloned()
            .and_then(|v| serde_json::from_value::<super::fabric_reconcile::AppliedBy>(v).ok())
        else {
            continue;
        };

        refresh_upstreams(state, &mut site)
            .await
            .map_err(|e| DomainError::Invalid(format!("endpoint {}: {}", site.name, e.message)))?;
        let spec =
            spec_of(&site).map_err(|e| DomainError::Invalid(format!("endpoint {}: {}", site.name, e.message)))?;
        let edges = current_edges(state, &site).await.map_err(|e| DomainError::Invalid(e.message))?;

        // The edges may have changed since the endpoint was saved.
        state.endpoints.check_static_roots(&edges, &spec).await?;
        let attach = spec.tls == forge_catalog::sites::Tls::Uploaded;
        let site_id = site.id.clone();
        let mut failed = Vec::new();

        for (e, spec) in per_edge(state, &spec, &edges).await.map_err(|e| DomainError::Invalid(e.message))? {
            let r = submit_and_wait(
                state,
                by.principal.clone(),
                by.context,
                e,
                NodeCommand::Site { action: SiteCommand::Apply, spec: Box::new(spec) },
                Duration::from_secs(150),
                Some(EndpointFlow { site: site_id.clone(), attach_certificate: attach }),
            )
            .await
            .map_err(|e| DomainError::Invalid(e.message))?;

            let status = match r["status"].as_str() {
                Some("succeeded") => "applied",
                Some("failed") => "failed",
                _ => "pending",
            };

            if status != "applied" {
                failed.push(format!("{e}: {}", r["error"].as_str().unwrap_or(status)));
            }

            site.edge_status[e.to_string()] = json!({ "status": status, "error": r["error"], "job_id": r["job_id"], "updated_at": state.clock.now().0 });
        }

        site.updated_at = state.clock.now();
        state.store.put_site(&site).await?;

        if !failed.is_empty() {
            return Err(DomainError::Conflict(format!(
                "endpoint {} did not apply on every edge: {}",
                site.name,
                failed.join("; ")
            )));
        }

        done.push(site.name.clone());
    }

    Ok(done)
}

/// The spec each edge gets. With Let's Encrypt on several edges, each issues
/// its own certificate and asks the others for challenges it does not hold.
pub(crate) async fn per_edge(
    state: &IngressArea,
    spec: &SiteSpec,
    edges: &[ServerId],
) -> ApiResult<Vec<(ServerId, SiteSpec)>> {
    let peers_of = if spec.tls == forge_catalog::sites::Tls::Acme && edges.len() > 1 {
        let r = forge_ingress::routing::Resolver::new(&state.routing).await?.for_edges(edges);
        edges.iter().map(|e| (*e, r.address_of(&e.to_string()))).collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let mut out = Vec::with_capacity(edges.len());

    for e in edges {
        let mut s = spec.clone();
        s.acme_peers = peers_of.iter().filter(|(id, _)| id != e).filter_map(|(_, a)| a.clone()).collect();
        s.access_log = profile_access_log(state, *e).await;
        out.push((*e, s));
    }

    Ok(out)
}

/// The main access log format of the ingress profile that manages edge `e`
/// (its cluster's, when `e` is one of that profile's edges); empty
/// (= `combined`) otherwise. Sites write their logs in their own `server`
/// blocks, which replaces the profile's `http {}`-level `access_log`.
pub(crate) async fn profile_access_log(state: &IngressArea, e: ServerId) -> String {
    let Ok(server) = state.store.get_server(e).await else { return String::new() };
    let Some(c) = server.cluster_id else { return String::new() };
    let Ok(Some((profile, _))) = super::ingress::load_profile(state, c).await else { return String::new() };
    let id = e.to_string();

    profile
        .ingress
        .filter(|i| i.edges.iter().any(|x| x.server_id == id))
        .map(|i| i.nginx.access_log)
        .filter(|a| a != "combined")
        .unwrap_or_default()
}

pub(crate) fn spec_of_site(site: &Site) -> ApiResult<SiteSpec> {
    spec_of(site)
}

pub(crate) async fn edges_now(state: &IngressArea, site: &Site) -> ApiResult<Vec<ServerId>> {
    current_edges(state, site).await
}
