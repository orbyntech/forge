//! Searching files.

use axum::Json;
use axum::extract::{Path, State};
use forge_core::ServerId;
use forge_core::files::{FileOp, RootSpec, SearchSpec};
use serde::Deserialize;
use serde_json::Value;

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::ApiResult;

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SearchBody {
    pub root: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[schemars(with = "serde_json::Value")]
    pub spec: SearchSpec,
}

/// Bounded filename and content search on the node.
pub async fn search(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<SearchBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Search { root: RootSpec::Node, path: parse_path(b.path.as_deref())?, spec: b.spec };
    run(&state, &caller, id, &root_id(b.root), op).await
}
