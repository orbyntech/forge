//! Creating, updating and deleting sites, and claiming their domains.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_catalog::SiteSpec;
use forge_catalog::sites::{PathAccess, RouteRule, RuleKind};
use forge_core::model::Site;
use forge_core::{Action, ServerId, WorkspaceId};
use serde::Serialize;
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
    input.settle_query_logging(None);
    resolve(&state, ws, &mut input).await?;
    forge_ingress::endpoints::prepare_basic_auth(&mut input.spec, None)?;
    check(&input)?;
    check_certificate(&state, ws, &input).await?;
    authorize_custom(&caller, &input.spec.custom, &input.edges).await?;
    authorize_static(&state, &caller, &input.spec, &input.edges).await?;

    let sites = state.sites.list().await?;
    if sites.iter().any(|s| s.name == input.spec.name) {
        return Err(ApiError::conflict(format!("a site named `{}` exists", input.spec.name)));
    }

    check_domains_free(&sites, ws, None, &input.spec.domains)?;
    check_default_free(&sites, ws, None, &input)?;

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
    let stored = spec_of(&site).ok();
    input.spec.name.clone_from(&site.name);
    input.settle_query_logging(stored.as_ref().map(|s| s.access_log_query));
    check_targets_ws(&state, ws, &input).await?;
    resolve(&state, ws, &mut input).await?;
    forge_ingress::endpoints::prepare_basic_auth(&mut input.spec, stored.as_ref())?;
    check(&input)?;
    check_certificate(&state, ws, &input).await?;
    authorize_custom(&caller, &input.spec.custom, &input.edges).await?;
    authorize_static(&state, &caller, &input.spec, &input.edges).await?;
    let sites = state.sites.list().await?;
    check_domains_free(&sites, ws, Some(&site.id), &input.spec.domains)?;
    check_default_free(&sites, ws, Some(&site.id), &input)?;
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
/// configuration is versioned there, who may reach it and whether it is up
/// are listed; basic-auth users by name only.
pub(crate) fn audit_detail(input: &SiteInput) -> Value {
    let s = &input.spec;
    json!({
        "site": s.name,
        "domains": s.domains,
        "kind": s.kind,
        "rules": s.rules.iter().map(AuditedRule::from).collect::<Vec<_>>(),
        "placement": input.placement,
        "default_site": s.default_site,
        "maintenance": s.maintenance,
        "deny": s.access.deny,
        "allow": s.access.allow,
        "rate_limit": s.rate_limit,
        "basic_auth_users": s.access.basic_auth.as_ref().map(|b| b.users.iter().map(|u| u.user.clone()).collect::<Vec<_>>()),
        "custom": s.custom,
    })
}

/// A path rule in the audit log, with the limits it has of its own.
#[derive(Serialize)]
struct AuditedRule<'a> {
    path: &'a str,
    kind: RuleKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    access: Option<&'a PathAccess>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate_limit: Option<u32>,
}

impl<'a> From<&'a RouteRule> for AuditedRule<'a> {
    fn from(r: &'a RouteRule) -> Self {
        Self { path: &r.path, kind: r.kind, access: r.access.as_ref(), rate_limit: r.rate_limit }
    }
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

    state.sites.delete(&id).await?;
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
    let Some((owner, domain)) = state.sites.save_claiming(site).await? else { return Ok(()) };

    Err(ApiError::new(
        StatusCode::CONFLICT,
        crate::error::ERR_DOMAIN_TAKEN,
        format!("the site `{owner}` already serves `{domain}`"),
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

/// Refuses a second endpoint that answers unknown names on one node and
/// port: Nginx takes only one. Only sites of workspace `ws` count: the answer
/// would tell about those of others, and there `nginx -t` refuses the apply.
pub(crate) fn check_default_free(
    sites: &[Site],
    ws: WorkspaceId,
    except: Option<&str>,
    input: &SiteInput,
) -> ApiResult<()> {
    if !input.spec.default_site {
        return Ok(());
    }

    let ports = |s: &SiteSpec| [s.http_port, s.https_port];

    let taken = sites.iter().filter(|s| s.workspace_id == ws && Some(s.id.as_str()) != except).any(|s| {
        spec_of(s).is_ok_and(|other| {
            other.default_site
                && ports(&other).iter().any(|p| ports(&input.spec).contains(p))
                && forge_ingress::sites::edges_of(s).iter().any(|e| input.edges.contains(e))
        })
    });

    if taken {
        return Err(ApiError::conflict("another endpoint on one of these nodes already answers unknown names"));
    }

    Ok(())
}

pub(crate) use forge_ingress::sites::spec_of;

/// Authorizes taking `site` on or off its edges. Nothing is changed before
/// every check passed; a site without edges is refused.
pub(crate) async fn authorize_edges(
    state: &IngressArea,
    caller: &Caller,
    site: &Site,
    action: &str,
) -> ApiResult<(SiteSpec, Vec<ServerId>)> {
    let spec = spec_of(site)?;
    let edges = state.sites.current_edges(site).await?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn input(extra: Value) -> SiteInput {
        let mut v = json!({
            "name": "shop", "domains": ["shop.example.com"], "upstreams": ["192.0.2.10:80"], "default_site": true,
            "edges": [ServerId::new()],
        });

        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }

        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn another_workspace_never_shows_through_the_answer_for_unknown_names() {
        let (ws, other) = (WorkspaceId::new(), WorkspaceId::new());
        let input = input(json!({}));
        let theirs = Site {
            id: "theirs".into(),
            workspace_id: other,
            name: "shop".into(),
            config: config_of(&input).unwrap(),
            edge_status: json!({}),
            created_at: forge_core::Timestamp(0),
            updated_at: forge_core::Timestamp(0),
        };
        let sites = [theirs];

        assert!(check_default_free(&sites, other, None, &input).is_err(), "in one workspace it is refused");
        assert!(check_default_free(&sites, other, Some("theirs"), &input).is_ok(), "not by itself");
        assert!(check_default_free(&sites, ws, None, &input).is_ok(), "nginx refuses it on the node");
    }

    #[test]
    fn the_audit_log_says_who_may_reach_an_endpoint() {
        let v = audit_detail(&input(json!({
            "maintenance": true, "access": { "allow": ["192.0.2.0/24"], "deny": ["192.0.2.9"] },
            "rules": [
                { "path": "/hooks/", "upstreams": ["192.0.2.10:80"], "access": {}, "rate_limit": 0 },
                { "path": "/api/", "upstreams": ["192.0.2.10:80"] },
            ],
        })));
        assert_eq!((&v["default_site"], &v["maintenance"]), (&json!(true), &json!(true)));
        assert_eq!((&v["allow"], &v["deny"]), (&json!(["192.0.2.0/24"]), &json!(["192.0.2.9"])));
        assert_eq!(v["rules"][0], json!({ "path": "/hooks/", "kind": "proxy", "access": {}, "rate_limit": 0 }));
        assert_eq!(v["rules"][1], json!({ "path": "/api/", "kind": "proxy" }));
    }
}
