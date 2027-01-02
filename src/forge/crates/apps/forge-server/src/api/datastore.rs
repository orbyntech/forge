//! The main data store (D-358), shown in the console under **Settings →
//! Data store**.
//!
//! * `GET /api/v1/server/datastore`: the engine, its size and what the
//!   tables hold, by area.
//! * `GET /api/v1/server/datastore/history`: how many entries clearing
//!   would delete.
//! * `POST /api/v1/server/datastore/clear`: deletes old finished history.
//! * `POST /api/v1/server/datastore/compact`: gives free room inside a
//!   SQLite file back to the disk.
//!
//! All of it is for platform administrators only: an access profile cannot
//! grant it. The writes also need an MFA-verified session.

use axum::Json;
use axum::extract::{Query, State};
use forge_core::datastore::StoreHistory;
use forge_core::{Action, EntityRef};
use forge_datastore::{AUDIT_CLEAR, AUDIT_COMPACT, Cleared, Compacted, DataStoreError, DataStoreView};
use serde::{Deserialize, Serialize};

use crate::api::areas::AdminState;
use crate::api::server_settings::{admin_guard, is_platform_admin};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

impl From<DataStoreError> for ApiError {
    fn from(e: DataStoreError) -> Self {
        match e {
            DataStoreError::Days { .. } => ApiError::bad_request(e.to_string()),
            DataStoreError::Busy | DataStoreError::NothingToCompact | DataStoreError::TooLarge { .. } => {
                ApiError::conflict(e.to_string())
            }
            DataStoreError::Store(d) => d.into(),
        }
    }
}

/// The refusal for anybody but a platform administrator.
const ADMINS_ONLY: &str = "the data store is for platform administrators";

/// What reading needs: `view` on the platform, which also holds an API key
/// to its scope, and the platform administrator role.
async fn read_guard(state: &AdminState, caller: &Caller) -> ApiResult<()> {
    caller.authorize(Action::View, EntityRef::platform()).await?;

    if !is_platform_admin(state, caller).await? {
        return Err(ApiError::forbidden(ADMINS_ONLY));
    }

    Ok(())
}

/// Which history, and from which age on.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HistoryRequest {
    #[schemars(with = "crate::api::schema_types::StoreHistory")]
    pub what: StoreHistory,
    /// At least 1 for live events and health history, 7 for the rest; at
    /// most 3650.
    pub older_than_days: u32,
}

#[derive(Debug, Serialize)]
pub struct HistoryCount {
    /// Entries that clearing would delete.
    pub entries: u64,
}

/// `GET /api/v1/server/datastore`
pub async fn get(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<DataStoreView>> {
    read_guard(&state, &caller).await?;

    Ok(Json(state.datastore.view().await?))
}

/// `GET /api/v1/server/datastore/history`
pub async fn history(
    State(state): State<AdminState>,
    caller: Caller,
    Query(q): Query<HistoryRequest>,
) -> ApiResult<Json<HistoryCount>> {
    read_guard(&state, &caller).await?;

    Ok(Json(HistoryCount { entries: state.datastore.count(q.what, q.older_than_days).await? }))
}

/// Records what came of a change, also when it was refused or failed.
async fn record<T: Serialize>(caller: &Caller, action: &str, done: &Result<T, DataStoreError>) -> ApiResult<()> {
    let platform = EntityRef::platform();

    match done {
        Ok(d) => {
            let details = serde_json::to_value(d).map_err(ApiError::internal)?;
            caller.audit(action, &platform, None, details).await;
        }
        Err(e) => caller.audit_denied(action, &platform, None, &e.to_string()).await,
    }

    Ok(())
}

/// `POST /api/v1/server/datastore/clear`
pub async fn clear(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<HistoryRequest>,
) -> ApiResult<Json<Cleared>> {
    admin_guard(&state, &caller, AUDIT_CLEAR, ADMINS_ONLY).await?;

    // In a task of its own: a client that goes away must not leave deleted
    // history without its audit record.
    let work = tokio::spawn(async move {
        let done = state.datastore.clear(req.what, req.older_than_days).await;
        record(&caller, AUDIT_CLEAR, &done).await?;

        ApiResult::Ok(done?)
    });

    Ok(Json(work.await.map_err(ApiError::internal)??))
}

/// `POST /api/v1/server/datastore/compact`
pub async fn compact(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<Compacted>> {
    admin_guard(&state, &caller, AUDIT_COMPACT, ADMINS_ONLY).await?;

    let work = tokio::spawn(async move {
        let done = state.datastore.compact().await;
        record(&caller, AUDIT_COMPACT, &done).await?;

        ApiResult::Ok(done?)
    });

    Ok(Json(work.await.map_err(ApiError::internal)??))
}
