//! The roots a caller may browse.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::ServerId;
use forge_core::files::{RootKind, RootSpec};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// The file roots the caller may open on a server, with permissions.
pub async fn roots(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<Value>> {
    let (os, roots) = state.files.roots(&actor(&caller), id).await.map_err(api_error)?;
    Ok(Json(json!({ "server_id": id, "os": os, "mfa": caller.ctx().mfa, "roots": roots })))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NewRoot {
    #[schemars(with = "crate::api::schema_types::RootKind")]
    pub kind: RootKind,
    pub label: String,
    /// Node path (service) or path inside the container.
    pub path: String,
    /// Full container id (container roots).
    #[serde(default)]
    pub container: Option<String>,
    #[serde(default = "yes")]
    pub read_only: bool,
    #[serde(default)]
    pub service_id: Option<String>,
}

pub(crate) fn yes() -> bool {
    true
}

/// Approves a service or container directory as a root (`file.admin`).
pub async fn add_root(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<NewRoot>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let base = parse_path(Some(&req.path))?;

    let spec = match req.kind {
        RootKind::Service => RootSpec::Dir { base },
        RootKind::Container => RootSpec::Container {
            container: req.container.ok_or_else(|| ApiError::bad_request("container roots need `container`"))?,
            base,
        },
        RootKind::Node => return Err(ApiError::bad_request("the whole-node root is built in")),
    };

    let root = state
        .files
        .add_root(&actor(&caller), id, req.kind, req.label, spec, req.read_only, req.service_id)
        .await
        .map_err(api_error)?;

    Ok((StatusCode::CREATED, Json(json!(root))))
}

/// Removes an approved root; files are not touched.
pub async fn delete_root(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, root)): Path<(ServerId, String)>,
) -> ApiResult<StatusCode> {
    state.files.delete_root(&actor(&caller), id, &root).await.map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}
