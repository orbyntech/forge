//! Apply, remove, cache, logs and DNS actions on a site.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use forge_catalog::SiteSpec;
use forge_core::model::Site;
use forge_core::ports::ServerRepository;
use forge_core::{Action, ServerId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{IngressArea, IngressState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_command::{NodeCommand, SiteCommand};

use super::*;
use forge_core::EntityRef;

/// Applies an endpoint's configuration to its edges.
pub async fn apply(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let mut site = load_visible(&state, &caller, ws, &id).await?;
    refresh_upstreams(&state, &mut site).await?;
    let checked = authorize_edges(&state, &caller, &site, "apply").await?;

    // Certificate renewals run later as whoever applied the endpoint last.
    site.edge_status["_applied_by"] = serde_json::to_value(super::fabric_reconcile::AppliedBy {
        principal: caller.principal(),
        context: caller.ctx(),
        at: state.clock.now(),
    })
    .map_err(forge_core::DomainError::internal)?;
    let edges = on_edges(&state, &caller, &mut site, SiteCommand::Apply, checked).await?;
    caller
        .audit(
            forge_core::audit_actions::SITE_APPLY,
            &EntityRef::workspace(site.workspace_id),
            Some(site.workspace_id),
            json!({ "site": site.name }),
        )
        .await;

    // When the cluster's ingress profile publishes DNS (with health-based
    // failover), it owns the records; per-endpoint records would fight it.
    if profile_dns_zone_server(&state, &site).await.is_some() {
        return Ok(Json(json!({ "edges": edges, "dns": null, "dns_managed_by": "profile" })));
    }

    let dns = match serde_json::from_value::<Option<DnsConfig>>(site.config["dns"].clone()).ok().flatten() {
        Some(d) => Some(publish_dns(&state, &caller, &spec_of(&site)?, &d).await?),
        None => None,
    };

    Ok(Json(json!({ "edges": edges, "dns": dns })))
}

/// Removes an endpoint's configuration from its edges.
pub async fn remove(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let mut site = load_visible(&state, &caller, ws, &id).await?;
    let checked = authorize_edges(&state, &caller, &site, "remove").await?;
    let edges = on_edges(&state, &caller, &mut site, SiteCommand::Remove, checked).await?;
    caller
        .audit(
            forge_core::audit_actions::SITE_REMOVE,
            &EntityRef::workspace(site.workspace_id),
            Some(site.workspace_id),
            json!({ "site": site.name }),
        )
        .await;

    Ok(Json(json!({ "edges": edges })))
}

/// `POST /sites/{id}/cache/clear`: empties the endpoint's proxy cache on
/// every edge (`proxy.manage` on each).
pub async fn clear_cache(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let site = load_visible(&state, &caller, ws, &id).await?;
    let (mut spec, edges) = authorize_edges(&state, &caller, &site, "clear_cache").await?;

    // Only `apply` needs the basic-auth users; no hashes in other jobs.
    spec.access.basic_auth = None;
    let mut results = Vec::new();

    for e in edges {
        let r = submit_and_wait(
            &state,
            caller.principal(),
            caller.ctx(),
            e,
            NodeCommand::Site { action: SiteCommand::ClearCache, spec: Box::new(spec.clone()) },
            Duration::from_secs(60),
            Some(EndpointFlow { site: site.id.clone(), attach_certificate: false }),
        )
        .await?;
        results.push(json!({ "server_id": e, "result": r }));
    }

    caller
        .audit(
            forge_core::audit_actions::SITE_CACHE_CLEAR,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "site": site.name }),
        )
        .await;

    Ok(Json(json!({ "edges": results })))
}

/// Which of an endpoint's logs to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    Access,
    Error,
}

/// Query of the endpoint log reader.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogQuery {
    /// The edge to read from (one of the endpoint's edges).
    #[schemars(with = "String")]
    pub server_id: ServerId,
    pub log: LogKind,
}

/// `GET /sites/{id}/logs?server_id=&log=access|error`: the last lines (up
/// to 1000, 512 KiB) of the endpoint's own log on one of its edges, and the
/// file's size. Needs `server.manage` on that edge; only this endpoint's log
/// files can be read.
pub async fn logs(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
    axum::extract::Query(q): axum::extract::Query<LogQuery>,
) -> ApiResult<Json<Value>> {
    let site = load_visible(&state, &caller, ws, &id).await?;
    let mut spec = spec_of(&site)?;
    spec.access.basic_auth = None;

    if !current_edges(&state, &site).await?.contains(&q.server_id) {
        return Err(ApiError::bad_request("that node is not one of this endpoint's edges"));
    }

    caller.authorize(Action::ServerManage, EntityRef::server(q.server_id)).await?;

    let action = match q.log {
        LogKind::Access => SiteCommand::AccessLog,
        LogKind::Error => SiteCommand::ErrorLog,
    };

    let r = run_on_node(
        &state,
        &caller,
        q.server_id,
        NodeCommand::Site { action, spec: Box::new(spec) },
        Duration::from_secs(20),
    )
    .await?;
    caller
        .audit(
            forge_core::audit_actions::SITE_LOGS_READ,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "site": site.name, "server_id": q.server_id, "log": action }),
        )
        .await;

    Ok(Json(r))
}

/// The DNS server of the site's cluster profile, if the profile publishes DNS.
pub(crate) async fn profile_dns_zone_server(state: &IngressArea, site: &Site) -> Option<String> {
    let cluster = site.config["cluster_id"].as_str()?.parse().ok()?;
    let (profile, _) = super::ingress::load_profile(state, cluster).await.ok()??;

    profile.ingress.and_then(|i| i.dns).map(|d| d.server_id)
}

/// Points every domain of the site at the edge addresses.
pub(crate) async fn publish_dns(
    state: &IngressArea,
    caller: &Caller,
    spec: &SiteSpec,
    d: &DnsConfig,
) -> ApiResult<Vec<Value>> {
    caller.authorize(Action::ProxyManage, EntityRef::server(d.server_id)).await?;
    let chosen: Vec<&String> =
        if d.mode == "active_standby" { d.addresses.iter().take(1).collect() } else { d.addresses.iter().collect() };
    let mut out = Vec::new();

    for domain in &spec.domains {
        for (rtype, family) in [("A", false), ("AAAA", true)] {
            let contents: Vec<&String> = chosen.iter().copied().filter(|a| a.contains(':') == family).collect();
            if contents.is_empty() {
                continue;
            }

            let op = json!({ "op": "set_records", "zone": d.zone, "name": format!("{domain}."), "rtype": rtype, "ttl": d.ttl, "contents": contents });
            let r = run_on_node(state, caller, d.server_id, NodeCommand::Dns { op }, Duration::from_secs(30)).await?;
            out.push(json!({ "name": domain, "type": rtype, "status": r["status"], "error": r["error"] }));
        }
    }

    Ok(out)
}

/// Runs a DNS operation for an endpoint.
pub async fn dns(
    State(state): State<IngressState>,
    caller: Caller,
    Path(server): Path<ServerId>,
    Json(op): Json<Value>,
) -> ApiResult<Json<Value>> {
    let r = run_on_node(&state, &caller, server, NodeCommand::Dns { op: op.clone() }, Duration::from_secs(25)).await?;

    if op["op"] != "zones" && op["op"] != "records" {
        let node = state.store.get_server(server).await?;
        caller
            .audit(
                forge_core::audit_actions::DNS_CHANGE,
                &EntityRef::server(server),
                Some(node.workspace_id),
                json!({ "op": op }),
            )
            .await;
    }

    Ok(Json(r))
}
