//! `/me/log-signals`: the caller's own saved log filters ("signals").
//!
//! A user only reads and writes their own signals, so no role is needed.
//! A signal stores a filter, never log data; applying it runs a log search
//! that checks `log.read` like any other. Changes are audited as
//! `user.log_signal.create`, `user.log_signal.update` and
//! `user.log_signal.delete`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::log_signals::{LogSignal, LogSignalFilter};
use forge_core::{EntityKind, EntityRef, LogSignalId, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::TelemetryState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_telemetry::log_signals::{AUDIT_SIGNAL_CREATE, AUDIT_SIGNAL_DELETE, AUDIT_SIGNAL_UPDATE, SignalError};

impl From<SignalError> for ApiError {
    fn from(e: SignalError) -> Self {
        match e {
            SignalError::Invalid(m) => ApiError::bad_request(m),
            SignalError::NotFound => ApiError::not_found(e.to_string()),
            SignalError::NameTaken(_) => {
                ApiError::new(StatusCode::CONFLICT, crate::error_codes::SIGNAL_NAME_TAKEN, e.to_string())
            }
            SignalError::Limit => ApiError::new(StatusCode::CONFLICT, crate::error_codes::SIGNAL_LIMIT, e.to_string()),
            SignalError::Store(d) => d.into(),
        }
    }
}

/// A signal's filter, as the Logs page URL has it. Fields combine with AND.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalFilter {
    /// Whole services, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    /// Single nodes of services, as `serviceId:serverId`; OR'ed with `services`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<String>,
    /// Only events from these nodes, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Only these levels (`Verbose`, `Debug`, `Information`, `Warning`, `Error`, `Fatal`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
    /// `ingest`, `container`, `journal`, `file`, `syslog` or `gelf`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Container name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Compose stack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// Search text: free words and `Property="value"` filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

impl TryFrom<SignalFilter> for LogSignalFilter {
    type Error = ApiError;

    fn try_from(f: SignalFilter) -> Result<Self, ApiError> {
        let levels =
            f.levels.iter().map(|l| l.parse().map_err(ApiError::bad_request)).collect::<Result<Vec<_>, _>>()?;
        let source = f
            .source
            .as_deref()
            .map(|s| {
                forge_core::logs::LogSource::parse(s).ok_or_else(|| {
                    ApiError::bad_request(format!(
                        "unknown source `{s}` (ingest, container, journal, file, syslog, gelf)"
                    ))
                })
            })
            .transpose()?;

        Ok(LogSignalFilter {
            services: f.services,
            instances: f.instances,
            nodes: f.nodes,
            levels,
            source,
            container: f.container,
            stack: f.stack,
            q: f.q,
        })
    }
}

impl From<&LogSignalFilter> for SignalFilter {
    fn from(f: &LogSignalFilter) -> Self {
        SignalFilter {
            services: f.services.clone(),
            instances: f.instances.clone(),
            nodes: f.nodes.clone(),
            levels: f.levels.iter().map(|l| l.as_str().to_owned()).collect(),
            source: f.source.map(|s| s.as_str().to_owned()),
            container: f.container.clone(),
            stack: f.stack.clone(),
            q: f.q.clone(),
        }
    }
}

/// One saved signal.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SignalItem {
    pub id: String,
    pub name: String,
    pub filter: SignalFilter,
    /// Epoch milliseconds.
    #[schemars(with = "i64")]
    pub created_at: Timestamp,
    /// Epoch milliseconds.
    #[schemars(with = "i64")]
    pub updated_at: Timestamp,
}

impl From<&LogSignal> for SignalItem {
    fn from(s: &LogSignal) -> Self {
        SignalItem {
            id: s.id.to_string(),
            name: s.name.clone(),
            filter: SignalFilter::from(&s.filter),
            created_at: s.created_at,
            updated_at: s.updated_at,
        }
    }
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SignalList {
    pub items: Vec<SignalItem>,
}

/// A signal to save, or the new name and filter of one.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignalBody {
    /// 1 to 60 characters, unique among your signals.
    pub name: String,
    pub filter: SignalFilter,
}

fn me(caller: &Caller) -> EntityRef {
    EntityRef::new(EntityKind::User, caller.session.user.id)
}

fn parse_id(id: &str) -> ApiResult<LogSignalId> {
    id.parse().map_err(|_| ApiError::not_found("log signal not found"))
}

/// The caller's signals, by name.
pub async fn list(State(state): State<TelemetryState>, caller: Caller) -> ApiResult<Json<SignalList>> {
    let items = state.log_signals.list(caller.session.user.id).await?.iter().map(SignalItem::from).collect();

    Ok(Json(SignalList { items }))
}

/// Saves the caller's current filter as a new signal.
pub async fn create(
    State(state): State<TelemetryState>,
    caller: Caller,
    Json(body): Json<SignalBody>,
) -> ApiResult<(StatusCode, Json<SignalItem>)> {
    let filter = LogSignalFilter::try_from(body.filter)?;
    let s = state.log_signals.create(caller.session.user.id, &body.name, &filter).await?;
    caller.audit(AUDIT_SIGNAL_CREATE, &me(&caller), None, json!({ "id": s.id, "name": s.name })).await;

    Ok((StatusCode::CREATED, Json(SignalItem::from(&s))))
}

/// Renames a signal or replaces its filter.
pub async fn update(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<String>,
    Json(body): Json<SignalBody>,
) -> ApiResult<Json<SignalItem>> {
    let id = parse_id(&id)?;
    let filter = LogSignalFilter::try_from(body.filter)?;
    let s = state.log_signals.update(caller.session.user.id, id, &body.name, &filter).await?;
    caller.audit(AUDIT_SIGNAL_UPDATE, &me(&caller), None, json!({ "id": s.id, "name": s.name })).await;

    Ok(Json(SignalItem::from(&s)))
}

/// Deletes a signal. Idempotent.
pub async fn delete(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let id = parse_id(&id)?;

    if state.log_signals.delete(caller.session.user.id, id).await? {
        caller.audit(AUDIT_SIGNAL_DELETE, &me(&caller), None, json!({ "id": id })).await;
    }

    Ok(StatusCode::NO_CONTENT)
}
