//! The delivery history of alarm notifications (#11, D-110): what was sent
//! where, and what happened. See [`super::notifications`] for who sees what.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::notifications::{Delivery, DeliveryAttempt, DeliveryFilter, DeliveryStatus};
use forge_core::{Action, AlarmId, ChannelId, DeliveryId, EntityRef, WorkspaceId};
use serde::{Deserialize, Serialize};

use super::notifications::{authorize_found, or_not_found};
use crate::api::areas::{HealthArea, HealthState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// A delivery with its attempts.
#[derive(Debug, Serialize)]
pub struct DeliveryView {
    #[serde(flatten)]
    pub delivery: Delivery,
    pub attempts: Vec<DeliveryAttempt>,
    /// The `Message-ID` of an email.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeliveryQuery {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Only this alarm's deliveries.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub alarm: Option<AlarmId>,
    /// Only deliveries to this channel.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub channel: Option<ChannelId>,
    /// `pending`, `sending`, `sent`, `failed` or `cancelled`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub status: Option<DeliveryStatus>,
    /// 1–500, default 100.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Drops deliveries of alarms on resources the caller cannot `view`. Test
/// messages name no resource and stay.
pub(super) async fn visible(
    state: &HealthArea,
    caller: &Caller,
    deliveries: Vec<Delivery>,
) -> ApiResult<Vec<Delivery>> {
    let targets = state.notifier.people.deliveries_seen_through(&deliveries).await?;
    let allowed = caller.can_many(Action::View, targets.iter().flatten().cloned().collect()).await;
    let mut allowed = allowed.into_iter();

    Ok(deliveries
        .into_iter()
        .zip(targets)
        .filter(|(_, target)| target.is_none() || allowed.next() == Some(true))
        .map(|(d, _)| d)
        .collect())
}

/// Hides the addresses of deliveries to people from callers who do not
/// manage notification channels; the count stays.
pub(super) async fn shown(caller: &Caller, ws: WorkspaceId, mut deliveries: Vec<Delivery>) -> Vec<Delivery> {
    if deliveries.iter().any(|d| d.recipients.is_some())
        && !caller.can(Action::NotificationManage, EntityRef::workspace(ws)).await
    {
        for r in deliveries.iter_mut().filter_map(|d| d.recipients.as_mut()) {
            r.redact();
        }
    }

    deliveries
}

/// `GET /api/v1/notification-deliveries`: newest first.
pub async fn list_deliveries(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<DeliveryQuery>,
) -> ApiResult<Json<Vec<Delivery>>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let mut filter =
        DeliveryFilter { workspace: Some(ws), alarm: q.alarm, channel: q.channel, status: q.status, before: None };

    // The view filter runs after the query: page on until the list is full
    // or the deliveries run out; bounded.
    let mut out: Vec<Delivery> = Vec::new();

    for _ in 0..20 {
        let page = state.notifier.deliveries(&filter, limit).await?;
        let full = page.len() == limit as usize;
        filter.before = page.last().map(|d| (d.created_at, d.id));
        out.extend(visible(&state, &caller, page).await?);

        if out.len() >= limit as usize || !full {
            break;
        }
    }

    out.truncate(limit as usize);

    Ok(Json(shown(&caller, ws, out).await))
}

/// `GET /api/v1/notification-deliveries/{id}`: the delivery and its
/// attempts. `alert.view` on its workspace is checked first, then `view` on
/// the alarm's resource; an unknown id, a delivery of a workspace the
/// caller may not read and one of a hidden resource all answer `404`.
pub async fn get_delivery(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<DeliveryId>,
) -> ApiResult<Json<DeliveryView>> {
    const MISSING: &str = "delivery not found";
    let (delivery, attempts) = state.notifier.delivery(id).await.map_err(|e| or_not_found(e, MISSING))?;
    authorize_found(&caller, Action::AlertView, delivery.workspace_id, MISSING).await?;

    if visible(&state, &caller, vec![delivery.clone()]).await?.is_empty() {
        return Err(ApiError::not_found(MISSING));
    }

    let ws = delivery.workspace_id;
    let message_id = state.notifier.message_id(&delivery).await?;

    Ok(Json(DeliveryView { delivery: shown(&caller, ws, vec![delivery]).await.remove(0), attempts, message_id }))
}
