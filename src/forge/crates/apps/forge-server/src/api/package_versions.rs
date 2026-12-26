//! Which versions of a package can be installed (DECISIONS.md D-323).
//!
//! * `GET  /api/v1/packages/{id}/versions` — the stored versions, newest
//!   first, with the time they were read.
//! * `POST /api/v1/packages/{id}/versions/refresh` — read them again, for
//!   this package only.
//! * `PUT  /api/v1/installations/{id}/update-notice` — skip an update, put
//!   it off, or show it again.
//! * `POST /api/v1/installations/{id}/rollback` — back to the version before
//!   the last update, where that is safe.
//!
//! The rules are `forge_nodes::package_versions` and `package_updates`.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_api_types::package::{NoticeChange, RefreshVersionsRequest};
use forge_core::audit_actions::{PACKAGE_ROLLBACK, PACKAGE_UPDATE_NOTICE};
use forge_core::model::{Job, Server};
use forge_core::package_versions::UpdateNotice;
use forge_core::{Action, DomainError, EntityRef, InstallationId, ServerId};
use forge_nodes::package_versions::{Refreshed, VersionFilter, VersionList};
use serde::Deserialize;
use serde_json::json;

use super::packages::run_as;
use crate::api::areas::{NodesArea, NodesState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 200;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct VersionsQuery {
    /// Matches a version or its release line, such as `17.`.
    #[serde(default)]
    pub q: String,
    /// Comma-separated node ids; without it, every node the caller sees.
    #[serde(default)]
    pub nodes: String,
    /// Also previews, betas and release candidates.
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub offset: usize,
    /// 1 to 200, 50 by default.
    pub limit: Option<usize>,
}

fn package(id: &str) -> ApiResult<&'static forge_catalog::Package> {
    forge_catalog::find(id).ok_or_else(|| DomainError::NotFound(format!("package `{id}`")).into())
}

/// The nodes of `ids` (all of them when empty) on which the caller may
/// `action`. A named node the caller may not use is refused.
async fn nodes(state: &NodesArea, caller: &Caller, ids: &[ServerId], action: Action) -> ApiResult<Vec<Server>> {
    if !ids.is_empty() {
        for id in ids {
            caller.authorize(action, EntityRef::server(*id)).await?;
        }
    }

    let mut all = state.servers.list_servers(None).await?;
    all.retain(|s| ids.is_empty() || ids.contains(&s.id));
    let allowed = caller.can_many(action, all.iter().map(|s| EntityRef::server(s.id)).collect()).await;

    Ok(all.into_iter().zip(allowed).filter_map(|(s, ok)| ok.then_some(s)).collect())
}

pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<String>,
    Query(q): Query<VersionsQuery>,
) -> ApiResult<Json<VersionList>> {
    let pkg = package(&id)?;
    let ids: Vec<ServerId> = q
        .nodes
        .split(',')
        .filter(|n| !n.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| ApiError::bad_request("nodes must be a comma-separated list of node ids"))?;
    let nodes = nodes(&state, &caller, &ids, Action::View).await?;
    let filter = VersionFilter {
        search: q.q,
        prereleases: q.prerelease,
        offset: q.offset,
        limit: q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
    };

    Ok(Json(state.package_versions.list(pkg, &nodes, &filter).await?))
}

pub async fn refresh(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<String>,
    Json(req): Json<RefreshVersionsRequest>,
) -> ApiResult<(StatusCode, Json<Refreshed>)> {
    let pkg = package(&id)?;
    let nodes = nodes(&state, &caller, &req.server_ids, Action::ServerManage).await?;

    if nodes.is_empty() {
        return Err(DomainError::Denied("listing versions needs a node you may manage".into()).into());
    }

    let refreshed = state.package_versions.refresh(pkg, &nodes, &run_as(&caller)).await?;

    Ok((StatusCode::ACCEPTED, Json(refreshed)))
}

pub async fn set_notice(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<InstallationId>,
    Json(req): Json<NoticeChange>,
) -> ApiResult<Json<UpdateNotice>> {
    let inst = state.packages.installation(id).await?;
    caller.authorize(Action::ServerManage, EntityRef::server(inst.server_id)).await?;
    let notice = state.package_updates.set_notice(&inst, &req).await?;
    caller
        .audit(
            PACKAGE_UPDATE_NOTICE,
            &EntityRef::server(inst.server_id),
            Some(inst.workspace_id),
            json!({ "package": inst.package, "version": inst.version, "change": req }),
        )
        .await;

    Ok(Json(notice))
}

pub async fn rollback(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<InstallationId>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let inst = state.packages.installation(id).await?;
    caller.authorize(Action::PackageManage, EntityRef::server(inst.server_id)).await?;
    let (build, job) = state.package_updates.go_back(&inst, run_as(&caller)).await?;
    caller
        .audit(
            PACKAGE_ROLLBACK,
            &EntityRef::server(inst.server_id),
            Some(inst.workspace_id),
            json!({
                "package": inst.package,
                "version": inst.version,
                "from": inst.versions.as_ref().map(|v| v.installed.clone()),
                "to": build,
                "job_id": job.id,
            }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(job)))
}
