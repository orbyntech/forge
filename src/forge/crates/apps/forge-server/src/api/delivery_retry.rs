//! `POST /api/v1/notification-deliveries/{id}/retry`: sends a failed alarm
//! notification again.
//!
//! The failed delivery stays as it is, with its attempts. A new delivery
//! for the same alarm event, policy and channel is queued, due now, and
//! returned (`202`); the dispatch loop sends it with the usual attempts. A
//! delivery is retried once: a second retry, a delivery that has not failed
//! and a test message answer `409` / `400`.
//!
//! Needs `notification.manage` on the delivery's workspace and `view` on
//! the alarm's resource; a delivery the caller may not see answers `404`.
//! Every outcome, a refusal included, is audited as
//! `notification.delivery.retry`.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::notifications::Delivery;
use forge_core::{Action, DeliveryId, EntityRef, audit_actions};
use serde_json::Value;

use super::deliveries::{shown, visible};
use super::notifications::{authorize_found, or_not_found};
use crate::api::areas::HealthState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

const MISSING: &str = "delivery not found";

/// `POST /api/v1/notification-deliveries/{id}/retry`: queues the failed
/// delivery `id` again; answers the new delivery.
pub async fn retry(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<DeliveryId>,
) -> ApiResult<(StatusCode, Json<Delivery>)> {
    let (old, _) = state.notifier.delivery(id).await.map_err(|e| or_not_found(e, MISSING))?;
    let ws = old.workspace_id;
    let target = EntityRef::workspace(ws);

    if let Err(e) = authorize_found(&caller, Action::NotificationManage, ws, MISSING).await {
        caller.audit_denied(audit_actions::NOTIFICATION_DELIVERY_RETRY, &target, Some(ws), "notification.manage").await;

        return Err(e);
    }

    if visible(&state, &caller, vec![old.clone()]).await?.is_empty() {
        caller.audit_denied(audit_actions::NOTIFICATION_DELIVERY_RETRY, &target, Some(ws), "view").await;

        return Err(ApiError::not_found(MISSING));
    }

    let details = Value::Object(serde_json::Map::from_iter([
        ("delivery".to_owned(), Value::from(id.to_string())),
        ("channel".to_owned(), Value::from(old.channel_id.to_string())),
        ("alarm".to_owned(), Value::from(old.alarm_id.map(|a| a.to_string()))),
    ]));

    let new = match state.notifier.retry_delivery(id).await {
        Ok(new) => new,
        Err(e) => {
            let error = e.to_string();
            caller.audit_failed(audit_actions::NOTIFICATION_DELIVERY_RETRY, &target, Some(ws), details, &error).await;

            return Err(e.into());
        }
    };

    let mut details = details;
    details["retry"] = Value::from(new.id.to_string());
    caller.audit(audit_actions::NOTIFICATION_DELIVERY_RETRY, &target, Some(ws), details).await;

    let new = shown(&caller, ws, vec![new]).await.remove(0);

    Ok((StatusCode::ACCEPTED, Json(new)))
}
