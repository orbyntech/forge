//! `GET /api/v1/events`: one WebSocket per UI session carrying what happens
//! in Forge, in words (D-324), and `GET /api/v1/events/recent`: its history.
//! Each event is authorized for the reader before it is sent: they must be
//! able to view every resource it names.
//!
//! The socket closes when the sign-in behind it ends (logout, password
//! change, revoked API key, expiry): checked every [`RECHECK`], and never
//! later than [`MAX_LIFETIME`] after it opened (#13 inventory).

use std::collections::HashMap;

use axum::Json;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use forge_core::activity::{Activity, MAX_PAGE};
use forge_core::{Action, EntityKind, EntityRef, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::api::areas::AdminState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// How often the sign-in behind an open socket is checked.
const RECHECK: std::time::Duration = std::time::Duration::from_secs(30);
/// Longest a socket stays open; the console reconnects.
const MAX_LIFETIME: std::time::Duration = std::time::Duration::from_secs(12 * 3600);

pub async fn subscribe(
    State(state): State<AdminState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    // Cross-site WebSocket hijacking guard: browsers always send Origin.
    if !crate::request_origin::origin_header_ok(&state, &origin, &headers) {
        return Err(ApiError::forbidden("origin not allowed"));
    }

    Ok(ws.max_message_size(64 * 1024).on_upgrade(move |socket| stream(state, caller, socket)))
}

async fn stream(state: AdminState, caller: Caller, mut socket: WebSocket) {
    let mut events = state.activity.subscribe();
    let mut signed_out = state.tenancy.signed_out.subscribe();
    let me = caller.session.user.id;
    let deadline = tokio::time::Instant::now() + MAX_LIFETIME;
    let mut recheck = tokio::time::interval(RECHECK);
    recheck.tick().await;

    loop {
        let event = tokio::select! {
            () = tokio::time::sleep_until(deadline) => break,
            u = signed_out.recv() => match u {
                Ok(u) if u == me => break,
                _ => continue,
            },
            _ = recheck.tick() => {
                if crate::auth::still_signed_in(&state, &caller).await {
                    continue;
                }
                break;
            }
            r = events.recv() => r,
            msg = socket.recv() => match msg {
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                _ => continue,
            },
        };

        let event = match event {
            Ok(e) => e,
            Err(RecvError::Lagged(n)) => {
                tracing::debug!(skipped = n, "slow event subscriber");
                continue;
            }
            Err(RecvError::Closed) => break,
        };

        if !may_see(&caller, &event).await {
            continue;
        }

        let Ok(text) = serde_json::to_string(event.as_ref()) else { continue };
        if socket.send(Message::Text(text.into())).await.is_err() {
            break;
        }
    }

    let _ = socket.send(Message::Close(None)).await;
}

/// Whether the caller may view everything the event names. An event that
/// names nothing is for nobody.
async fn may_see(caller: &Caller, event: &Activity) -> bool {
    for resource in &event.visible_to {
        if !caller.can(Action::View, resource.clone()).await {
            return false;
        }
    }

    !event.visible_to.is_empty()
}

/// Default page of the history.
const DEFAULT_LIMIT: u32 = 200;
/// Most pages read for one request when most events are not the caller's.
const MAX_PAGES: usize = 5;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RecentQuery {
    /// Events to return: 1 to 500, default 200.
    pub limit: Option<u32>,
    /// Only events before this time, epoch ms (the next page).
    pub before: Option<i64>,
    /// Also routine checks that Forge ran on its own.
    #[serde(default)]
    pub background: bool,
}

#[derive(Debug, Serialize)]
pub struct Recent {
    /// Newest first.
    pub events: Vec<Activity>,
}

/// The latest events, so that the panel keeps them over a refresh.
pub async fn recent(
    State(state): State<AdminState>,
    caller: Caller,
    Query(q): Query<RecentQuery>,
) -> ApiResult<Json<Recent>> {
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_PAGE);
    let wanted = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut before = q.before.map(Timestamp);
    let mut events: Vec<Activity> = Vec::new();

    for _ in 0..MAX_PAGES {
        let page = state.activity.recent(before, q.background, limit).await?;
        let full = page.len() == wanted;
        before = page.last().map(|a| a.at);
        events.extend(visible(&caller, page).await);

        if !full || events.len() >= wanted {
            break;
        }
    }

    events.truncate(wanted);

    Ok(Json(Recent { events }))
}

/// The events of `page` that the caller may see. Each resource is checked
/// once, and resources of one kind together: they share their lookups.
async fn visible(caller: &Caller, page: Vec<Activity>) -> Vec<Activity> {
    let mut by_kind: HashMap<EntityKind, Vec<EntityRef>> = HashMap::new();
    let mut allowed: HashMap<EntityRef, bool> = HashMap::new();

    for r in page.iter().flat_map(|a| &a.visible_to) {
        if allowed.insert(r.clone(), false).is_none() {
            by_kind.entry(r.kind).or_default().push(r.clone());
        }
    }

    for refs in by_kind.into_values() {
        let answers = caller.can_many(Action::View, refs.clone()).await;
        allowed.extend(refs.into_iter().zip(answers));
    }

    let seen = |a: &Activity| !a.visible_to.is_empty() && a.visible_to.iter().all(|r| allowed.get(r) == Some(&true));

    page.into_iter().filter(seen).collect()
}
