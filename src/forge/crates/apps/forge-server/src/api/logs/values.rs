//! `GET /api/v1/logs/values`: the most frequent values of one name (D-348).

use axum::Json;
use axum::extract::{Query, State};
use forge_core::log_filter::{MAX_VALUES, NotCountable, ValueField};
use forge_telemetry::log_values::{TopValues, top_values};

use super::query::{LogsQuery, build_query, places};
use crate::api::areas::TelemetryState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

const DEFAULT_VALUES: u32 = 10;

/// `GET /api/v1/logs/values`: how often each value of `name` occurs in the
/// events the filters of `GET /logs` select.
pub async fn values(
    State(state): State<TelemetryState>,
    caller: Caller,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<TopValues>> {
    let refuse = |e: NotCountable| ApiError::bad_request(e.to_string());
    let name = q.name.as_deref().ok_or_else(|| refuse(NotCountable::Name))?;
    let field = ValueField::parse(name).map_err(refuse)?;
    let (query, services) = build_query(&state, &caller, &q).await?;
    let places = places(&state, &services, field.place.as_slice()).await?;
    let limit = q.limit.unwrap_or(DEFAULT_VALUES).clamp(1, MAX_VALUES / 10);

    Ok(Json(top_values(state.analytics.as_ref(), &places, &query, name, limit).await?))
}
