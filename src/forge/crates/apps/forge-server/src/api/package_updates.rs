//! Package updates: what is installed, which newer build the node's package
//! repositories offer, and what the vendor has released (DECISIONS.md D-035).
//!
//! * `GET  /api/v1/package-updates` — one row per installation that came
//!   from a package repository, with the installed, candidate and running
//!   builds, the update kind and the vendor's release line (LTS, latest, EOL).
//! * `GET  /api/v1/package-releases` — vendor release lines (LTS, latest, EOL).
//! * `POST /api/v1/package-updates/check` — ask every node for fresh facts.
//! * `POST /api/v1/installations/{id}/update` — `{build}`: upgrade to exactly
//!   that build (the node's candidate, or a newer one of its version list).
//! * `PUT  /api/v1/installations/{id}/policy` — `{update_policy}`: `notify` or
//!   `auto_patch` (patch and revision updates applied automatically).
//!
//! The rules and the background loop are `forge_nodes::package_updates`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::{Installation, Job, PackageRelease};
use forge_core::{Action, EntityRef, InstallationId};
use forge_nodes::package_updates::{UpdateRow, check_policy, checkable, row};
use serde_json::{Value, json};

use super::packages::run_as;
use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::ApiResult;

/// Vendor release lines per catalog product (public vendor data).
pub async fn releases(State(state): State<NodesState>, _caller: Caller) -> ApiResult<Json<Vec<PackageRelease>>> {
    Ok(Json(state.installations.list_releases().await?))
}

pub async fn list(State(state): State<NodesState>, caller: Caller) -> ApiResult<Json<Vec<UpdateRow>>> {
    let all = state.installations.list_installations(None).await?;
    let allowed = caller.can_many(Action::View, all.iter().map(|i| EntityRef::server(i.server_id)).collect()).await;
    let releases = state.package_updates.releases_by_product().await?;
    let notices = state.package_updates.notices().await?;
    let now = state.platform.clock.now();

    Ok(Json(
        all.iter()
            .zip(allowed)
            .filter(|(_, ok)| *ok)
            .filter_map(|(i, _)| row(i, &releases, notices.get(&i.id), now))
            .collect(),
    ))
}

/// Asks every node the caller manages for fresh build facts.
pub async fn check(State(state): State<NodesState>, caller: Caller) -> ApiResult<(StatusCode, Json<Value>)> {
    let all: Vec<Installation> =
        state.installations.list_installations(None).await?.into_iter().filter(checkable).collect();
    let allowed =
        caller.can_many(Action::ServerManage, all.iter().map(|i| EntityRef::server(i.server_id)).collect()).await;
    let mut jobs = 0;

    for (i, _) in all.iter().zip(allowed).filter(|(_, ok)| *ok) {
        state.packages.submit(i, "versions", None, run_as(&caller)).await?;
        jobs += 1;
    }

    let updates = state.package_updates.clone();
    tokio::spawn(async move { updates.refresh_releases(false).await });

    Ok((StatusCode::ACCEPTED, Json(json!({ "checks": jobs }))))
}

pub async fn update(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<InstallationId>,
    Json(req): Json<forge_api_types::package::UpdateRequest>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let inst = state.packages.installation(id).await?;
    caller.authorize(Action::PackageManage, EntityRef::server(inst.server_id)).await?;
    let job = state.package_updates.start_update(&inst, &req.build, req.accept_major, run_as(&caller)).await?;
    caller
        .audit(
            forge_core::audit_actions::PACKAGE_UPDATE,
            &EntityRef::server(inst.server_id),
            Some(inst.workspace_id),
            json!({
                "package": inst.package,
                "version": inst.version,
                "from": inst.versions.as_ref().map(|v| v.installed.clone()),
                "to": req.build,
                "job_id": job.id,
            }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub async fn set_policy(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<InstallationId>,
    Json(req): Json<forge_api_types::package::PolicyRequest>,
) -> ApiResult<Json<Installation>> {
    check_policy(&req.update_policy)?;
    let mut inst = state.packages.installation(id).await?;
    caller.authorize(Action::PackageManage, EntityRef::server(inst.server_id)).await?;
    state.package_updates.set_policy(&mut inst, &req.update_policy, run_as(&caller)).await?;
    caller
        .audit(
            forge_core::audit_actions::PACKAGE_UPDATE_POLICY,
            &EntityRef::server(inst.server_id),
            Some(inst.workspace_id),
            json!({ "package": inst.package, "version": inst.version, "update_policy": inst.update_policy }),
        )
        .await;

    Ok(Json(inst))
}
