//! App Store: catalog, multi-node installs and package lifecycle.
//!
//! * `GET  /api/v1/catalog` — packages and the roadmap.
//! * `POST /api/v1/packages/install` — `{package, version, params, server_ids}`;
//!   one `package.action` job per node.
//! * `GET  /api/v1/installations?server_id=` — what is installed where.
//! * `POST /api/v1/installations/{id}/actions` — `{action}`: start, stop,
//!   restart, status, uninstall (or install again to repair).
//!
//! `package.manage` (MFA) is checked here for clear errors and again by the
//! job engine on every step; the node helper re-validates against its own
//! compiled-in catalog.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::model::{Installation, Job};
use forge_core::{Action, EntityRef, InstallationId, ServerId};
use forge_nodes::packages::{Packages, RunAs, Started};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::{NodesArea, NodesState};
use crate::auth::Caller;
use crate::error::ApiResult;

#[derive(Debug, Serialize)]
pub struct RoadmapItem {
    pub name: &'static str,
    pub description: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub packages: Vec<PackageView>,
    pub roadmap: Vec<RoadmapItem>,
}

/// A catalog package with how it integrates with Forge.
#[derive(Debug, Serialize)]
pub struct PackageView {
    #[serde(flatten)]
    pub package: &'static forge_catalog::Package,
    pub integration: Option<forge_catalog::integration::Integration>,
}

pub async fn catalog(_caller: Caller) -> Json<Catalog> {
    Json(Catalog {
        packages: forge_catalog::CATALOG
            .iter()
            .map(|p| PackageView { package: p, integration: forge_catalog::integration::integration(p.id) })
            .collect(),
        roadmap: forge_catalog::ROADMAP.iter().map(|(name, description)| RoadmapItem { name, description }).collect(),
    })
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    #[schemars(with = "Option<String>")]
    pub server_id: Option<ServerId>,
}

pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<Installation>>> {
    let all = state.installations.list_installations(q.server_id).await?;
    let allowed = caller.can_many(Action::View, all.iter().map(|i| EntityRef::server(i.server_id)).collect()).await;

    Ok(Json(all.into_iter().zip(allowed).filter_map(|(i, ok)| ok.then_some(i)).collect()))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct InstallRequest {
    pub package: String,
    pub version: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    #[schemars(with = "Vec<String>")]
    pub server_ids: Vec<ServerId>,
}

fn run_as(caller: &Caller) -> RunAs {
    RunAs { principal: caller.principal(), context: caller.ctx() }
}

/// Submits a `package.action` job for an installation as `principal`
/// (see [`Packages::submit`]).
pub(crate) async fn submit_as(
    state: &NodesArea,
    principal: forge_core::Principal,
    context: forge_core::AuthzContext,
    i: &Installation,
    action: &str,
    build: Option<&str>,
) -> ApiResult<Job> {
    Ok(state.packages.submit(i, action, build, RunAs { principal, context }).await?)
}

pub async fn install(
    State(state): State<NodesState>,
    caller: Caller,
    Json(req): Json<InstallRequest>,
) -> ApiResult<(StatusCode, Json<Vec<Started>>)> {
    Ok((StatusCode::ACCEPTED, Json(start_install(&state, &caller, req).await?)))
}

/// Validates and starts an install on each node (`package.manage` on each,
/// checked before anything starts). Also used for service runtimes.
pub(crate) async fn start_install(state: &NodesArea, caller: &Caller, req: InstallRequest) -> ApiResult<Vec<Started>> {
    let v = Packages::validate_install(&req.package, &req.version, &req.params, req.server_ids.len())?;

    // Check every node before starting anything, so a request either starts
    // everywhere or nowhere.
    let mut targets = Vec::new();

    for &id in &req.server_ids {
        caller.authorize(Action::PackageManage, EntityRef::server(id)).await?;
        targets.push(state.packages.check_target(&v, id).await?);
    }

    let plan = state.packages.plan(v);
    let who = run_as(caller);
    let mut started = Vec::new();

    for target in targets {
        let (server_id, workspace_id) = (target.server.id, target.server.workspace_id);
        let s = state.packages.start(&plan, target, &who).await?;
        let inst = &s.installation;
        caller
            .audit(
                forge_core::audit_actions::PACKAGE_INSTALL,
                &EntityRef::server(server_id),
                Some(workspace_id),
                json!({ "package": inst.package, "version": inst.version, "params": inst.params, "job_id": s.job.id }),
            )
            .await;
        started.push(s);
    }

    Ok(started)
}

pub async fn action(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<InstallationId>,
    Json(req): Json<forge_api_types::package::ActionRequest>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let inst = state.packages.installation(id).await?;
    let read_only = Packages::check_action(&inst, &req.action)?;
    let needed = if read_only { Action::ServerManage } else { Action::PackageManage };
    caller.authorize(needed, EntityRef::server(inst.server_id)).await?;
    let job = state.packages.run_action(&inst, &req.action, read_only, run_as(&caller)).await?;

    if !read_only {
        caller
            .audit(
                &format!("package.{}", req.action),
                &EntityRef::server(inst.server_id),
                Some(inst.workspace_id),
                json!({ "package": inst.package, "version": inst.version, "job_id": job.id }),
            )
            .await;
    }

    Ok((StatusCode::ACCEPTED, Json(job)))
}
