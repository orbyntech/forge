//! The analytics store for administrators (D-297), shown under
//! **Administration → Settings → Analytics**.
//!
//! * `GET /api/v1/analytics/storage`: sizes, row counts and columns.
//! * `GET /api/v1/analytics/storage/services`: log events per service.
//! * `GET /api/v1/analytics/logs/export`: stored log events as a file
//!   (`analytics_export`).
//! * `POST /api/v1/analytics/query`: runs one `SELECT` or `DELETE`; a
//!   `DELETE` without `confirm` only counts the rows it matches.
//! * `/api/v1/analytics/queries`: queries saved under a name, shared by
//!   everyone who may query the store.
//!
//! All of it needs `analytics.query` on the workspace (Admin and Platform
//! admin): the store mixes the rows of every environment. Running a
//! statement also needs an MFA-verified session.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::analytics_sql::{AnalyticsQuery, ServiceLogs, SqlOutcome, StorageStats};
use forge_core::{Action, AnalyticsQueryId, EntityKind, EntityRef, Timestamp, WorkspaceId};
use forge_telemetry::analytics_queries::{
    AUDIT_QUERY_DELETE_ROWS, AUDIT_QUERY_RUN, AUDIT_SAVED_CREATE, AUDIT_SAVED_DELETE, AUDIT_SAVED_UPDATE,
    SavedQueryError,
};
use serde::{Deserialize, Serialize};

use crate::api::areas::TelemetryState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// Characters of a statement the audit log keeps.
const AUDIT_SQL_CHARS: usize = 2_000;

impl From<SavedQueryError> for ApiError {
    fn from(e: SavedQueryError) -> Self {
        match e {
            SavedQueryError::Invalid(m) => ApiError::bad_request(m),
            SavedQueryError::NotFound => ApiError::not_found(e.to_string()),
            SavedQueryError::NameTaken(_) => {
                ApiError::new(StatusCode::CONFLICT, crate::error_codes::QUERY_NAME_TAKEN, e.to_string())
            }
            SavedQueryError::Limit => {
                ApiError::new(StatusCode::CONFLICT, crate::error_codes::QUERY_LIMIT, e.to_string())
            }
            SavedQueryError::Store(d) => d.into(),
        }
    }
}

/// The audit record of a statement.
#[derive(Debug, Serialize)]
struct RunAudit<'a> {
    sql: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    table: Option<&'a str>,
    /// Rows returned or deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    rows: Option<u64>,
}

/// The audit record of a change to a saved query.
#[derive(Debug, Serialize)]
struct SavedAudit<'a> {
    id: AnalyticsQueryId,
    name: &'a str,
    sql: String,
}

fn excerpt(sql: &str) -> String {
    sql.chars().take(AUDIT_SQL_CHARS).collect()
}

pub(super) fn details(d: &impl Serialize) -> ApiResult<serde_json::Value> {
    serde_json::to_value(d).map_err(ApiError::internal)
}

pub(super) async fn guard(caller: &Caller, ws: WorkspaceId) -> ApiResult<EntityRef> {
    let target = EntityRef::new(EntityKind::Workspace, ws);
    caller.authorize(Action::AnalyticsQuery, target.clone()).await?;

    Ok(target)
}

/// `GET /api/v1/analytics/storage`
pub async fn storage(State(state): State<TelemetryState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<StorageStats>> {
    guard(&caller, ws).await?;

    Ok(Json(state.analytics_queries.storage().await?))
}

#[derive(Debug, Serialize)]
pub struct ServiceLogsList {
    pub items: Vec<ServiceLogs>,
}

/// `GET /api/v1/analytics/storage/services`
pub async fn log_services(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<ServiceLogsList>> {
    guard(&caller, ws).await?;

    Ok(Json(ServiceLogsList { items: state.analytics_queries.log_services().await? }))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRequest {
    /// One `SELECT`, or `DELETE FROM <table> WHERE <condition>`.
    pub sql: String,
    /// Most rows to return: 1 to 5000, 500 by default.
    pub limit: Option<u32>,
    /// Delete the rows a `DELETE` matches; otherwise they are only counted.
    #[serde(default)]
    pub confirm: bool,
}

/// `POST /api/v1/analytics/query`
pub async fn run(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<RunRequest>,
) -> ApiResult<Json<SqlOutcome>> {
    let target = guard(&caller, ws).await?;
    caller.require_mfa(AUDIT_QUERY_RUN, &target).await?;

    let mut audit = RunAudit { sql: excerpt(&req.sql), table: None, rows: None };

    match state.analytics_queries.run(&req.sql, req.limit, req.confirm).await {
        Ok(outcome) => {
            let action = match &outcome {
                SqlOutcome::Rows(r) => {
                    audit.rows = u64::try_from(r.rows.len()).ok();
                    AUDIT_QUERY_RUN
                }
                // A count of what would go: nothing was read or changed.
                SqlOutcome::WouldDelete { .. } => return Ok(Json(outcome)),
                SqlOutcome::Deleted { table, rows } => {
                    audit.table = Some(table);
                    audit.rows = Some(*rows);
                    AUDIT_QUERY_DELETE_ROWS
                }
            };

            caller.audit(action, &target, Some(ws), details(&audit)?).await;

            Ok(Json(outcome))
        }
        Err(e) => {
            // A delete that stopped may have deleted some rows.
            if req.confirm {
                caller.audit_failed(AUDIT_QUERY_DELETE_ROWS, &target, Some(ws), details(&audit)?, &e.to_string()).await;
            }

            Err(e.into())
        }
    }
}

/// One saved query.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SavedQuery {
    pub id: String,
    pub name: String,
    pub sql: String,
    /// Epoch milliseconds.
    #[schemars(with = "i64")]
    pub created_at: Timestamp,
    /// Epoch milliseconds.
    #[schemars(with = "i64")]
    pub updated_at: Timestamp,
}

impl From<AnalyticsQuery> for SavedQuery {
    fn from(q: AnalyticsQuery) -> Self {
        Self { id: q.id.to_string(), name: q.name, sql: q.sql, created_at: q.created_at, updated_at: q.updated_at }
    }
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SavedQueryList {
    pub items: Vec<SavedQuery>,
}

/// A query to save, or the new name and SQL of one.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SavedQueryBody {
    /// 1 to 80 characters, unique.
    pub name: String,
    pub sql: String,
}

fn parse_id(id: &str) -> ApiResult<AnalyticsQueryId> {
    id.parse().map_err(|_| SavedQueryError::NotFound.into())
}

fn saved_details(q: &AnalyticsQuery) -> ApiResult<serde_json::Value> {
    details(&SavedAudit { id: q.id, name: &q.name, sql: excerpt(&q.sql) })
}

/// `GET /api/v1/analytics/queries`
pub async fn list(State(state): State<TelemetryState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<SavedQueryList>> {
    guard(&caller, ws).await?;
    let items = state.analytics_queries.list().await?.into_iter().map(SavedQuery::from).collect();

    Ok(Json(SavedQueryList { items }))
}

/// `POST /api/v1/analytics/queries`
pub async fn create(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(body): Json<SavedQueryBody>,
) -> ApiResult<(StatusCode, Json<SavedQuery>)> {
    let target = guard(&caller, ws).await?;
    let q = state.analytics_queries.create(&body.name, &body.sql).await?;
    caller.audit(AUDIT_SAVED_CREATE, &target, Some(ws), saved_details(&q)?).await;

    Ok((StatusCode::CREATED, Json(q.into())))
}

/// `PUT /api/v1/analytics/queries/{id}`
pub async fn update(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
    Json(body): Json<SavedQueryBody>,
) -> ApiResult<Json<SavedQuery>> {
    let target = guard(&caller, ws).await?;
    let q = state.analytics_queries.update(parse_id(&id)?, &body.name, &body.sql).await?;
    caller.audit(AUDIT_SAVED_UPDATE, &target, Some(ws), saved_details(&q)?).await;

    Ok(Json(q.into()))
}

/// `DELETE /api/v1/analytics/queries/{id}`. Idempotent.
pub async fn delete(
    State(state): State<TelemetryState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let target = guard(&caller, ws).await?;

    if let Some(q) = state.analytics_queries.delete(parse_id(&id)?).await? {
        caller.audit(AUDIT_SAVED_DELETE, &target, Some(ws), saved_details(&q)?).await;
    }

    Ok(StatusCode::NO_CONTENT)
}
