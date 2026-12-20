//! `GET /api/v1/alarms/stats?since=`: a workspace's alarm statistics for the
//! alerts overview: alarms fired and resolved per day, the rules that fire
//! most, the mean time to resolve and how notification deliveries fared.
//!
//! Counts cover the whole workspace, so they need `alert.view` and `view` on
//! the workspace (not only on some of its resources).

use axum::Json;
use axum::extract::{Query, State};
use forge_api_types::alert::{AlarmDay, DeliveryCounts, RuleFired};
use forge_core::{Action, EntityRef, Timestamp, WorkspaceId};
use serde::Deserialize;

use crate::api::areas::HealthState;
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AlarmStatsQuery {
    /// The workspace (default: this deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Start of the window, epoch ms (default: 30 days back; at most 200
    /// days are counted).
    #[serde(default)]
    pub since: Option<i64>,
}

/// `GET /api/v1/alarms/stats`: the workspace's alarm statistics since
/// `since`, one bucket per UTC day.
pub async fn stats(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<AlarmStatsQuery>,
) -> ApiResult<Json<forge_api_types::alert::AlarmStats>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;

    let s = state.stats.summary(ws, q.since.map(Timestamp)).await?;

    Ok(Json(forge_api_types::alert::AlarmStats {
        per_day: s.per_day.into_iter().map(|d| AlarmDay { t: d.t, fired: d.fired, resolved: d.resolved }).collect(),
        per_rule: s
            .per_rule
            .into_iter()
            .map(|r| RuleFired { rule_id: r.rule_id, rule_name: r.rule_name, fired: r.fired })
            .collect(),
        mttr_ms: s.mttr_ms,
        deliveries: DeliveryCounts {
            sent: s.deliveries.sent,
            failed: s.deliveries.failed,
            pending: s.deliveries.pending,
        },
    }))
}
