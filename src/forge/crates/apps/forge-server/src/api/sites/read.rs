//! Listing, loading and previewing sites.

use axum::Json;
use axum::extract::{Path, State};
use forge_catalog::ingress::Target;
use forge_core::model::Site;
use forge_core::ports::{ServerRepository, SiteRepository};
use forge_core::{Action, EntityRef, ServerId};
use serde::Serialize;
use serde_json::{Value, json};

use crate::api::areas::{IngressArea, IngressState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

use super::*;

/// Per endpoint, whether the caller may view it (one batched check).
pub(crate) async fn visible_sites(caller: &Caller, sites: &[Site]) -> Vec<bool> {
    let scopes: Vec<Vec<EntityRef>> = sites.iter().map(site_scopes).collect();
    let mut allowed = caller.can_many(Action::View, scopes.iter().flatten().cloned().collect()).await.into_iter();

    // Consume every answer of a site, so the next site starts at its own.
    scopes
        .iter()
        .map(|s| s.iter().map(|_| allowed.next().unwrap_or(false)).collect::<Vec<_>>().contains(&true))
        .collect()
}

/// The endpoint `id` of workspace `ws`, if the caller may view it: `view`
/// on its cluster or one of its edges, else `view` on the workspace (a
/// recorded refusal).
pub(crate) async fn load_visible(
    state: &IngressArea,
    caller: &Caller,
    ws: forge_core::WorkspaceId,
    id: &str,
) -> ApiResult<Site> {
    let site = load(state, ws, id).await?;
    if !visible_sites(caller, std::slice::from_ref(&site)).await.first().copied().unwrap_or(false) {
        caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    }

    Ok(site)
}

/// `GET /sites`: any role in the workspace may list; each endpoint is shown
/// when the caller may view its cluster or one of its edge nodes. Without
/// any role here the request is refused (and recorded).
pub async fn list(State(state): State<IngressState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<Site>>> {
    let sites = state.store.list_workspace_sites(ws).await?;

    // `view` on the workspace shows every endpoint, those on no cluster or
    // edge included.
    if caller.can(Action::View, EntityRef::workspace(ws)).await {
        return Ok(Json(sites.into_iter().map(redacted).collect()));
    }

    if !forge_identity::console_access::is_member(&state.store, &state.store, caller.session.user.id, ws).await? {
        caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    }

    let allowed = visible_sites(&caller, &sites).await;

    Ok(Json(sites.into_iter().zip(allowed).filter_map(|(s, ok)| ok.then_some(redacted(s))).collect()))
}

/// A site of workspace `ws`; sites of other workspaces are not found.
pub(crate) async fn load(state: &IngressArea, ws: forge_core::WorkspaceId, id: &str) -> ApiResult<Site> {
    state
        .store
        .get_site(id)
        .await?
        .filter(|s| s.workspace_id == ws)
        .ok_or_else(|| ApiError::not_found("site not found"))
}

/// Returns one endpoint.
pub async fn get(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<Json<Site>> {
    Ok(Json(redacted(load_visible(&state, &caller, ws, &id).await?)))
}

/// Typed targets must belong to the caller's workspace (a node or a service
/// of another workspace is not found).
pub(crate) async fn check_targets_ws(
    state: &IngressArea,
    ws: forge_core::WorkspaceId,
    input: &SiteInput,
) -> ApiResult<()> {
    use forge_core::ports::ServiceRepository;
    let mut all: Vec<&Target> = input.targets.iter().chain(&input.standby_targets).collect();

    for r in &input.spec.rules {
        all.extend(r.targets.iter().chain(&r.standby_targets));
    }

    for t in all {
        match t {
            Target::Node { server_id, .. } => {
                let id: ServerId = server_id.parse().map_err(|_| ApiError::bad_request("invalid node id"))?;
                let found = match state.store.get_server(id).await {
                    Ok(s) => s.workspace_id == ws,
                    Err(forge_core::DomainError::NotFound(_)) => false,
                    Err(e) => return Err(e.into()),
                };

                if !found {
                    return Err(ApiError::bad_request(format!("node {server_id} not found")));
                }
            }
            Target::App { service_id, .. } => {
                let id: forge_core::ServiceId =
                    service_id.parse().map_err(|_| ApiError::bad_request("invalid service id"))?;
                let found = state.store.get_service(id).await?.is_some_and(|a| a.workspace_id == ws);
                if !found {
                    return Err(ApiError::bad_request(format!("service {service_id} not found")));
                }
            }
            Target::Swarm { cluster_id, .. } => {
                let id: forge_core::ClusterId =
                    cluster_id.parse().map_err(|_| ApiError::bad_request("invalid cluster id"))?;

                let found = match forge_core::ports::ClusterRepository::get_cluster(&state.store, id).await {
                    Ok(c) => c.workspace_id == ws,
                    Err(forge_core::DomainError::NotFound(_)) => false,
                    Err(e) => return Err(e.into()),
                };

                if !found {
                    return Err(ApiError::bad_request(format!("cluster {cluster_id} not found")));
                }
            }
            Target::External { .. } => {}
        }
    }

    Ok(())
}

/// One typed target of a preview with the addresses it resolves to.
#[derive(Debug, Serialize)]
pub(crate) struct PreviewTarget {
    pub(crate) target: Target,
    pub(crate) standby: bool,
    pub(crate) upstreams: Vec<Value>,
}

/// `POST /sites/preview`.
#[derive(Debug, Serialize)]
pub struct Preview {
    /// `https` with TLS (the variant the edges run), else `http`.
    pub(crate) variant: &'static str,
    /// The main configuration the edges run (read-only).
    pub(crate) config: String,
    pub(crate) http: String,
    pub(crate) https: Option<String>,
    /// The custom configuration file as written to the edges.
    pub(crate) custom: String,
    /// The first refusal in the custom configuration (line and directive).
    pub(crate) custom_error: Option<forge_catalog::sites::CustomError>,
    pub(crate) edges: Vec<ServerId>,
    pub(crate) upstreams: Vec<String>,
    pub(crate) standby: Vec<String>,
    pub(crate) targets: Vec<PreviewTarget>,
}

/// A stand-in hash so a preview renders while passwords stay unknown (the
/// main configuration never contains hashes).
pub(crate) const PREVIEW_HASH: &str =
    "$6$preview$aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// `POST /sites/preview`: takes the same body as `POST /sites` and returns
/// the rendered config, the edges and, per typed target, the upstream
/// addresses the edges would use — resolved exactly as on save and apply.
/// A refused custom configuration is reported in `custom_error` (with its
/// line) instead of failing the preview. Read-only: nothing is stored and
/// no node is contacted.
pub async fn preview(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(mut input): Json<SiteInput>,
) -> ApiResult<Json<Preview>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    check_targets_ws(&state, ws, &input).await?;
    resolve(&state, ws, &mut input).await?;

    if let Some(auth) = input.spec.access.basic_auth.as_mut() {
        for u in &mut auth.users {
            u.password = None;
            PREVIEW_HASH.clone_into(&mut u.hash);
        }
    }

    let custom_error = input.spec.check_custom().err();
    let mut checked = input.spec.clone();
    checked.custom.clear();
    checked.validate().map_err(ApiError::bad_request)?;
    let r = forge_ingress::routing::Resolver::new(&state.routing).await?.for_edges(&input.edges);
    let mut targets = Vec::new();

    for (list, standby) in [(&input.targets, false), (&input.standby_targets, true)] {
        for t in list {
            let upstreams: Vec<Value> = r
                .expand(&state.routing, t, standby)
                .await?
                .into_iter()
                .map(|u| json!({ "address": u.address, "standby": u.standby, "server_id": u.server_id, "state": u.state }))
                .collect();
            targets.push(PreviewTarget { target: t.clone(), standby, upstreams });
        }
    }

    let spec = if custom_error.is_none() { &input.spec } else { &checked };

    // The variant the edges will run: HTTPS only with TLS (F-10). `https` is
    // null without TLS, since it would point at certificates that never exist.
    let with_tls = spec.tls != forge_catalog::sites::Tls::Off;

    Ok(Json(Preview {
        variant: if with_tls { "https" } else { "http" },
        config: spec.render(with_tls),
        http: spec.render(false),
        https: with_tls.then(|| spec.render(true)),
        custom: input.spec.render_custom(),
        custom_error,
        edges: input.edges.clone(),
        upstreams: spec.upstreams.clone(),
        standby: spec.standby.clone(),
        targets,
    }))
}
