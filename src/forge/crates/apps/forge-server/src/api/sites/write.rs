//! Creating, updating and deleting sites, and claiming their domains.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_catalog::SiteSpec;
use forge_core::model::Site;
use forge_core::ports::SiteRepository;
use forge_core::{Action, ServerId, WorkspaceId};
use serde_json::{Value, json};

use crate::api::areas::{IngressArea, IngressState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

use super::*;

/// Creates an endpoint.
pub async fn create(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(mut input): Json<SiteInput>,
) -> ApiResult<(StatusCode, Json<Site>)> {
    caller.authorize(Action::WorkspaceManage, EntityRef::workspace(ws)).await?;
    check_targets_ws(&state, ws, &input).await?;
    resolve(&state, ws, &mut input).await?;
    crate::endpoints::prepare_basic_auth(&mut input.spec, None)?;
    check(&input)?;
    check_certificate(&state, ws, &input).await?;
    authorize_custom(&caller, &input.spec.custom, &input.edges).await?;
    authorize_static(&state, &caller, &input.spec, &input.edges).await?;

    let sites = state.store.list_sites().await?;
    if sites.iter().any(|s| s.name == input.spec.name) {
        return Err(ApiError::conflict(format!("a site named `{}` exists", input.spec.name)));
    }

    check_domains_free(&sites, ws, None, &input.spec.domains)?;

    let now = state.clock.now();
    let site = Site {
        id: forge_core::JobId::new().to_string(),
        workspace_id: ws,
        name: input.spec.name.clone(),
        config: config_of(&input)?,
        edge_status: json!({}),
        created_at: now,
        updated_at: now,
    };
    save_claiming(&state, &site).await?;
    caller
        .audit(forge_core::audit_actions::SITE_CREATE, &EntityRef::workspace(ws), Some(ws), audit_detail(&input))
        .await;

    Ok((StatusCode::CREATED, Json(redacted(site))))
}

/// Updates an endpoint.
pub async fn update(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
    Json(mut input): Json<SiteInput>,
) -> ApiResult<Json<Site>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::workspace(ws)).await?;
    let mut site = load(&state, ws, &id).await?;
    input.spec.name.clone_from(&site.name);
    check_targets_ws(&state, ws, &input).await?;
    resolve(&state, ws, &mut input).await?;
    crate::endpoints::prepare_basic_auth(&mut input.spec, spec_of(&site).ok().as_ref())?;
    check(&input)?;
    check_certificate(&state, ws, &input).await?;
    authorize_custom(&caller, &input.spec.custom, &input.edges).await?;
    authorize_static(&state, &caller, &input.spec, &input.edges).await?;
    check_domains_free(&state.store.list_sites().await?, ws, Some(&site.id), &input.spec.domains)?;
    site.config = config_of(&input)?;
    site.updated_at = state.clock.now();
    save_claiming(&state, &site).await?;

    // Custom configurations are versioned in the audit log.
    caller
        .audit(forge_core::audit_actions::SITE_UPDATE, &EntityRef::workspace(ws), Some(ws), audit_detail(&input))
        .await;

    Ok(Json(redacted(site)))
}

/// What the audit log records of a saved endpoint: the custom
/// configuration is versioned there; basic-auth users by name only.
pub(crate) fn audit_detail(input: &SiteInput) -> Value {
    let s = &input.spec;
    json!({
        "site": s.name,
        "domains": s.domains,
        "kind": s.kind,
        "rules": s.rules.iter().map(|r| json!({ "path": r.path, "kind": r.kind })).collect::<Vec<_>>(),
        "placement": input.placement,
        "basic_auth_users": s.access.basic_auth.as_ref().map(|b| b.users.iter().map(|u| u.user.clone()).collect::<Vec<_>>()),
        "custom": s.custom,
    })
}

/// Deletes an endpoint.
pub async fn delete(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::WorkspaceManage, EntityRef::workspace(ws)).await?;
    let site = load(&state, ws, &id).await?;
    if site.edge_status.as_object().is_some_and(|m| m.values().any(|v| v["status"] == "applied")) {
        return Err(ApiError::conflict(format!(
            "the site is still applied on its edge nodes; remove it from them first: forge sites remove {}",
            site.name
        )));
    }

    state.store.delete_site(&id).await?;
    caller
        .audit(
            forge_core::audit_actions::SITE_DELETE,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "site": site.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

use forge_core::EntityRef;
use forge_core::model::domain_key;

/// Writes `site` and claims its domains in one transaction (D-203): the
/// database refuses a domain another save claimed after the check above.
pub(crate) async fn save_claiming(state: &IngressArea, site: &Site) -> ApiResult<()> {
    let Err(taken) = state.store.save_site_claiming(site).await? else { return Ok(()) };
    let owner = state.store.get_site(&taken.site_id).await?.map_or(taken.site_id.clone(), |s| s.name);

    Err(ApiError::new(
        StatusCode::CONFLICT,
        crate::error::ERR_DOMAIN_TAKEN,
        format!("the site `{owner}` already serves `{}`", taken.domain),
    ))
}

/// The first other site of workspace `ws` (not `except`) that lists one of
/// `domains`, with that domain. Case-insensitive.
pub(crate) fn domain_owner<'a>(
    sites: &'a [Site],
    ws: WorkspaceId,
    except: Option<&str>,
    domains: &[String],
) -> Option<(&'a str, String)> {
    let wanted: Vec<String> = domains.iter().map(|d| domain_key(d)).collect();

    sites.iter().filter(|s| s.workspace_id == ws && Some(s.id.as_str()) != except).find_map(|s| {
        let theirs = s.config["spec"]["domains"].as_array()?;

        theirs
            .iter()
            .filter_map(Value::as_str)
            .map(domain_key)
            .find(|d| wanted.contains(d))
            .map(|d| (s.name.as_str(), d))
    })
}

/// Refuses (409 `domain_taken`) a domain another site already serves: two
/// sites would fight over the same host on the edges.
pub(crate) fn check_domains_free(
    sites: &[Site],
    ws: WorkspaceId,
    except: Option<&str>,
    domains: &[String],
) -> ApiResult<()> {
    let Some((site, domain)) = domain_owner(sites, ws, except, domains) else { return Ok(()) };

    Err(ApiError::new(
        StatusCode::CONFLICT,
        crate::error::ERR_DOMAIN_TAKEN,
        format!("the site `{site}` already serves `{domain}`"),
    ))
}

pub(crate) fn spec_of(site: &Site) -> ApiResult<SiteSpec> {
    let mut v = site.config["spec"].clone();
    v["name"] = json!(site.name);

    serde_json::from_value(v).map_err(|e| ApiError::bad_request(format!("stored site is invalid: {e}")))
}

pub(crate) fn edges_of(site: &Site) -> Vec<ServerId> {
    serde_json::from_value(site.config["edges"].clone()).unwrap_or_default()
}

/// Current edges: the cluster profile's when the site belongs to a cluster.
pub(crate) async fn current_edges(state: &IngressArea, site: &Site) -> ApiResult<Vec<ServerId>> {
    let Some(c) = site.config["cluster_id"].as_str().and_then(|c| c.parse().ok()) else { return Ok(edges_of(site)) };
    let Some((profile, _)) = super::ingress::load_profile(state, c).await? else { return Ok(edges_of(site)) };

    Ok(profile.ingress.map(|i| i.edges.iter().filter_map(|e| e.server_id.parse().ok()).collect()).unwrap_or_default())
}

/// Authorizes taking `site` on or off its edges. Nothing is changed before
/// every check passed; a site without edges is refused.
pub(crate) async fn authorize_edges(
    state: &IngressArea,
    caller: &Caller,
    site: &Site,
    action: &str,
) -> ApiResult<(SiteSpec, Vec<ServerId>)> {
    let spec = spec_of(site)?;
    let edges = current_edges(state, site).await?;
    if edges.is_empty() {
        return Err(ApiError::bad_request("this endpoint has no edge nodes"));
    }

    for e in &edges {
        caller.authorize(Action::ProxyManage, EntityRef::server(*e)).await?;
    }

    if action == "apply" {
        authorize_custom(caller, &spec.custom, &edges).await?;

        // The key of an uploaded certificate leaves the vault for these edges
        // (and only these): its own permission. The job runner checks it again
        // on each edge before the key is unsealed.
        if spec.tls == forge_catalog::sites::Tls::Uploaded {
            caller.authorize(Action::CertificateUse, EntityRef::workspace(site.workspace_id)).await?;
        }

        // The edges may have changed with the cluster profile since saving.
        authorize_static(state, caller, &spec, &edges).await?;
    }

    Ok((spec, edges))
}
