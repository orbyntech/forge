//! Shared helpers of the stacks API.

use std::collections::BTreeMap;

use axum::http::StatusCode;
use forge_catalog::stacks::{self as cat, parse_env, valid_stack_name};
use forge_core::ports::TenancyRepository;
use forge_core::stacks::{Stack, StackRepository};
use forge_core::{EntityKind, EntityRef, EnvironmentId, ServerId, StackId};

use crate::api::areas::StacksArea;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::stacks::{Deps, Plan, ns_slug, plan};

/// A 500 whose message is `e`, shown to the client.
pub(crate) fn internal_with_detail(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, crate::error_codes::INTERNAL, e.to_string())
}

pub(crate) fn ns_ref(id: EnvironmentId) -> EntityRef {
    EntityRef::new(EntityKind::Environment, id)
}

pub(crate) fn sha256(s: &str) -> String {
    hex::encode(ring::digest::digest(&ring::digest::SHA256, s.as_bytes()))
}

pub(crate) fn deps(state: &StacksArea) -> Deps<'_> {
    Deps {
        servers: &state.store,
        clusters: &state.store,
        fabrics: &state.store,
        files: &state.store,
        facts: &state.store,
        forge_dns: state.config.dns.second_tier(),
    }
}

pub(crate) async fn load(state: &StacksArea, id: StackId) -> ApiResult<Stack> {
    state.store.get_stack(id).await?.ok_or_else(|| ApiError::not_found("stack not found"))
}

pub(crate) async fn ns_name(state: &StacksArea, id: EnvironmentId) -> ApiResult<String> {
    let ns = state.store.get_environment(id).await?;
    let slug = ns_slug(&ns.name);
    if !valid_stack_name(&slug) {
        return Err(ApiError::bad_request(format!("environment `{}` has no usable short name", ns.name)));
    }

    Ok(slug)
}

/// `.env` text → variables (or `None` to keep the stored ones).
pub(crate) fn env_input(text: Option<&str>) -> ApiResult<Option<BTreeMap<String, String>>> {
    text.map(|t| parse_env(t).map_err(ApiError::bad_request)).transpose()
}

#[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
pub(crate) async fn plan_for(
    state: &StacksArea,
    ws: forge_core::WorkspaceId,
    server: ServerId,
    ns: &str,
    name: &str,
    dir: Option<&str>,
    content: &str,
    env: &BTreeMap<String, String>,
) -> ApiResult<Plan> {
    plan(&deps(state), ws, server, ns, name, dir, content, env, true).await.map_err(ApiError::bad_request)
}

/// The plan of a stack in a Swarm cluster's environment: no per-node split,
/// the swarm policy (D-171). `None` for other environments.
pub(crate) async fn swarm_plan(
    state: &StacksArea,
    caller: &Caller,
    environment: EnvironmentId,
    name: &str,
    content: &str,
    env: &BTreeMap<String, String>,
) -> ApiResult<Option<Plan>> {
    if state.swarm.swarm_of_environment(environment).await?.is_none() {
        return Ok(None);
    }

    let draft = crate::swarm_stacks::Draft { environment, name, content, env: env.clone() };
    let p = state.swarm_stacks.prepare_draft(draft, true, &caller.principal().to_string()).await?;
    let tree = crate::stacks::parse_compose(content).map_err(ApiError::bad_request)?;

    Ok(Some(Plan { tree, interpolated: p.part.compose, nodes: Vec::new(), report: p.report }))
}

pub(crate) fn check_dir(dir: Option<&str>) -> ApiResult<Option<String>> {
    match dir.map(str::trim).filter(|d| !d.is_empty()) {
        None => Ok(None),
        Some(d) => cat::normalize_abs(d)
            .map(Some)
            .ok_or_else(|| ApiError::bad_request("the folder must be an absolute path without `..`")),
    }
}
