//! Exposing a stack through Nginx, and its image tag watch.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::stacks::StackNode;
use forge_core::{Action, ServerId, StackId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::StacksState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExposeInput {
    pub service: String,
    /// The published (host) port of the service.
    pub port: u16,
    pub domains: Vec<String>,
    /// `off`, `acme` or `uploaded`.
    #[serde(default)]
    pub tls: Option<String>,
    #[serde(default)]
    pub acme_email: Option<String>,
    #[serde(default)]
    pub cert_id: Option<String>,
    /// Edge nodes with Nginx; or use `cluster_id` for a cluster's ingress profile.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    pub edges: Vec<ServerId>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<forge_core::ClusterId>,
}

/// Creates a Site (Nginx) for a deployed service. The upstream is the
/// service's registered service: its nodes at their cluster network
/// address. Without a cluster network ports bind to loopback, so the edge
/// must be the service's own node.
pub async fn expose(
    State(state): State<StacksState>,
    caller: Caller,
    ws: Ws,
    Path(id): Path<StackId>,
    Json(input): Json<ExposeInput>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;
    let nodes: Vec<StackNode> =
        state.stacks.list_nodes(id).await?.into_iter().filter(|n| n.services.contains(&input.service)).collect();

    if nodes.is_empty() {
        return Err(ApiError::conflict("deploy the service before exposing it"));
    }

    let app = forge_core::ports::ServiceRepository::list_services(&*state.services, Some(stack.environment_id))
        .await?
        .into_iter()
        .find(|a| {
            a.runtime == forge_core::model::ServiceRuntime::ComposeService
                && a.spec["stack_id"] == json!(stack.id)
                && a.spec["service"] == json!(input.service)
        })
        .ok_or_else(|| ApiError::conflict("the service is not registered yet; refresh the stack"))?;
    let ips = forge_nodes::mesh::fabric_ips(&*state.fabrics, stack.workspace_id).await;
    let mesh = nodes.iter().all(|n| ips.contains_key(&n.server_id.to_string()));
    let target = if mesh {
        json!({ "kind": "app", "service_id": app.id.to_string(), "port": input.port })
    } else {
        if nodes.len() != 1 || input.cluster_id.is_some() || input.edges != [nodes[0].server_id] {
            return Err(ApiError::bad_request(
                "this node has no cluster network, so the service listens on 127.0.0.1 only: choose the service's own node as the only edge (with Nginx), or set up the cluster network",
            ));
        }

        json!({ "kind": "external", "address": format!("127.0.0.1:{}", input.port) })
    };

    let site = json!({
        "name": format!("{}-{}", stack.name, input.service),
        "domains": input.domains,
        "upstreams": [],
        "tls": input.tls.unwrap_or_else(|| "off".into()),
        "acme_email": input.acme_email.unwrap_or_default(),
        "cert_id": input.cert_id.unwrap_or_default(),
        "edges": input.edges,
        "cluster_id": input.cluster_id,
        "targets": [target],
    });
    let site_input: super::sites::SiteInput =
        serde_json::from_value(site).map_err(|e| ApiError::bad_request(format!("invalid site: {e}")))?;
    let audit = json!({ "stack": stack.name, "service": input.service, "port": input.port, "domains": input.domains });
    let (status, Json(created)) =
        super::sites::create(State(state.ingress.clone()), caller.clone(), ws, Json(site_input)).await?;
    caller
        .audit(forge_core::audit_actions::STACK_EXPOSE, &ns_ref(stack.environment_id), Some(stack.workspace_id), audit)
        .await;

    Ok((status, Json(json!({ "site": created, "next": "Apply the site on its edges from Sites" }))))
}

/// `GET /stacks/{id}/watch`: the stack's tag watch, or `null`.
pub async fn get_watch(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<Json<Option<crate::tag_watch::Watch>>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;

    Ok(Json(crate::stack_tag_watch::get(&*state.settings, id).await?))
}

/// `PUT /stacks/{id}/watch`: follow the tags of the stack's images (D-201).
/// The server checks their registries every `interval_minutes` and deploys
/// the stack again with `pull` when one moves, as the caller.
pub async fn set_watch(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(input): Json<forge_api_types::service::WatchInput>,
) -> ApiResult<Json<crate::tag_watch::Watch>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;

    if state.swarm.swarm_of_environment(stack.environment_id).await?.is_some() {
        return Err(ApiError::bad_request("a stack in a Swarm cluster cannot watch its tags"));
    }

    let images = forge_stacks::stack_plans::images(&*state.stacks, &state.envelope, &stack).await?;
    let mut known = BTreeMap::new();

    for image in &images {
        known.insert(image.clone(), state.registries.registry_for(stack.workspace_id, image).await?.is_some());
    }

    let is_known = |i: &str| known.get(i).copied().unwrap_or(false);
    crate::stack_tag_watch::check(&images, input.interval_minutes, &is_known).map_err(ApiError::bad_request)?;
    let window =
        input.window.as_deref().map(crate::tag_watch::Window::parse).transpose().map_err(ApiError::bad_request)?;

    // A changed setting keeps the digest seen so far: no deploy for it.
    let previous = crate::stack_tag_watch::get(&*state.settings, id).await?;
    let w = crate::tag_watch::Watch {
        interval_minutes: input.interval_minutes,
        window,
        by: caller.principal(),
        digest: previous.as_ref().and_then(|p| p.digest.clone()),
        checked_at: None,
        last_error: None,
        pending: false,
        deployed_digest: None,
        triggered: previous.as_ref().and_then(|p| p.triggered.clone()),
        result: None,
        failures: 0,
        triggered_jobs: Vec::new(),
        deploy_failures: 0,
    };
    crate::stack_tag_watch::put(&*state.settings, id, &w, state.clock.now()).await?;
    caller
        .audit(
            crate::stack_tag_watch::AUDIT_SET,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({ "stack": stack.name, "images": images, "interval_minutes": w.interval_minutes, "window": input.window }),
        )
        .await;

    Ok(Json(w))
}

/// `DELETE /stacks/{id}/watch`: stop following the tags.
pub async fn delete_watch(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<StatusCode> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;
    crate::stack_tag_watch::remove(&*state.settings, id).await?;
    caller
        .audit(
            crate::stack_tag_watch::AUDIT_OFF,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({ "stack": stack.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
