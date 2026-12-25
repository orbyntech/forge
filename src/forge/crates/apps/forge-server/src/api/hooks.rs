//! The public end of deploy webhooks (D-159): `POST /hooks/{token}` deploys
//! the webhook's target as its creator, or as its service account (`run_as`); `GET /hooks/{token}/jobs/{job}`
//! reports a job this webhook started. No session: the secret URL (and the
//! signature, when set) is the credential. Rate-limited per source address
//! (before any lookup) and per webhook; every delivery is recorded.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use forge_core::deploy_feed::DeploySource;
use forge_core::model::Job;
use forge_core::webhooks::{Delivery, DeliveryOutcome, Webhook, WebhookTarget};
use forge_core::{JobId, WebhookDeliveryId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::WorkloadsState;
use crate::deploy::strategy::ImageChange;
use crate::webhooks::{Rejection, SignatureHeaders};

/// Largest delivery body read (CI payloads are small).
pub const MAX_BODY: usize = 64 * 1024;
pub const AUDIT_DELIVER: &str = "webhook.deliver";

#[derive(Debug, Deserialize)]
pub struct TagQuery {
    #[serde(default)]
    pub tag: Option<String>,
}

/// A refused delivery's answer.
#[derive(Debug, Serialize)]
struct Refused<'a> {
    error: &'a str,
}

/// An accepted delivery's answer: the jobs started and where to follow the
/// deploy (the first node's, or the whole rollout).
#[derive(Debug, Serialize)]
struct Accepted {
    jobs: Vec<JobId>,
    status_url: Option<String>,
}

fn answer(status: StatusCode, message: &str) -> Response {
    (status, Json(Refused { error: message })).into_response()
}

async fn record(
    state: &WorkloadsState,
    w: &Webhook,
    outcome: DeliveryOutcome,
    reason: &str,
    job: Option<JobId>,
    tag: Option<String>,
    ip: &str,
) {
    let d = Delivery {
        id: WebhookDeliveryId::new(),
        webhook_id: w.id,
        at: state.clock.now(),
        outcome,
        reason: reason.chars().take(MAX_REASON).collect(),
        job_id: job,
        tag,
        source_ip: ip.to_owned(),
    };

    if let Err(e) = state.webhooks.repo.add_delivery(&d).await {
        tracing::warn!(webhook = %w.id, error = %e, "recording a webhook delivery failed");
    }
}

/// Longest tag recorded (Docker's own limit).
const MAX_TAG: usize = 128;
/// Longest delivery reason recorded.
const MAX_REASON: usize = 500;

/// The tag a delivery asks for, as recorded: `?tag=`, else a JSON body's
/// `"tag"`; cut (a longer one is refused anyway). Which source is honoured
/// is decided by [`crate::webhooks::WebhookService::verify`]: a signed
/// webhook refuses `?tag=`.
fn requested_tag(q: &TagQuery, body: &[u8]) -> Option<String> {
    q.tag.clone().or_else(|| crate::webhooks::body_tag(body)).map(|t| t.chars().take(MAX_TAG + 1).collect())
}

pub async fn fire(
    State(state): State<WorkloadsState>,
    State(callers): State<crate::auth::WebhookCallers>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Path(token): Path<String>,
    Query(q): Query<TagQuery>,
    body: Bytes,
) -> Response {
    let ip = crate::client_addr::client_ip(&headers, peer, &state.config.trusted_proxies());
    if !state.webhooks.allow_ip(ip) {
        return answer(StatusCode::TOO_MANY_REQUESTS, "too many requests");
    }

    let w = match state.webhooks.by_token(&token).await {
        Ok(Some(w)) => w,
        Ok(None) => return answer(StatusCode::NOT_FOUND, "no such webhook"),
        Err(e) => {
            tracing::error!(error = %e, "webhook lookup failed");
            return answer(StatusCode::SERVICE_UNAVAILABLE, "try again later");
        }
    };

    let ip_text = ip.to_string();
    let tag = requested_tag(&q, &body);

    if !state.webhooks.allow_hook(w.id) {
        record(&state, &w, DeliveryOutcome::RateLimited, "rate limited", None, tag, &ip_text).await;
        return answer(StatusCode::TOO_MANY_REQUESTS, "too many deliveries; slow down");
    }

    let h = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let sig = SignatureHeaders {
        hub_signature_256: h("x-hub-signature-256"),
        github_delivery: h("x-github-delivery"),
        gitlab_token: h("x-gitlab-token"),
        gitlab_event: h("x-gitlab-event-uuid"),
        forge_signature: h("x-forge-signature"),
        forge_timestamp: h("x-forge-timestamp"),
    };

    let tag = match state.webhooks.verify(&w, &sig, &body, q.tag.as_deref()).await {
        Ok(t) => t,
        Err(r) => {
            record(&state, &w, DeliveryOutcome::Rejected, &r.to_string(), None, tag, &ip_text).await;

            let status = match r {
                Rejection::BadSignature | Rejection::Stale => StatusCode::UNAUTHORIZED,
                Rejection::MissingDeliveryId => StatusCode::BAD_REQUEST,
                Rejection::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
                Rejection::Disabled => StatusCode::FORBIDDEN,
                Rejection::Replayed => StatusCode::CONFLICT,
                Rejection::TagNotAllowed | Rejection::TagRefused => StatusCode::UNPROCESSABLE_ENTITY,
            };

            let message = if r == Rejection::Replayed {
                crate::webhooks::replay_hint(w.signature).to_owned()
            } else {
                r.to_string()
            };

            return answer(status, &message);
        }
    };

    let caller = match callers.get(&w).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            let who = if w.run_as.is_some() { "service account" } else { "creator" };
            let reason = format!("the webhook's {who} is gone or disabled");
            record(&state, &w, DeliveryOutcome::Failed, &reason, None, tag, &ip_text).await;

            return answer(StatusCode::FORBIDDEN, &format!("the webhook's {who} can no longer deploy"));
        }
        Err(e) => {
            tracing::error!(webhook = %w.id, error = %e.message, "loading the webhook's caller failed");
            return answer(StatusCode::SERVICE_UNAVAILABLE, "try again later");
        }
    };

    match deploy(&state, &caller, &w, tag.as_deref()).await {
        Ok(jobs) => {
            // Runtime installs come first; the deploy waits for them.
            let install = forge_nodes::jobs::package::KIND;
            let first = jobs.iter().find(|j| j.kind != install).or(jobs.first()).map(|j| j.id);
            let jobs: Vec<JobId> = jobs.iter().map(|j| j.id).collect();
            record(&state, &w, DeliveryOutcome::Accepted, "", first, tag.clone(), &ip_text).await;
            let target = EntityRefFor(&w);
            caller
                .audit(
                    AUDIT_DELIVER,
                    &target.entity(),
                    Some(w.workspace_id),
                    json!({ "webhook": w.id, "tag": tag, "jobs": jobs, "source_ip": ip_text }),
                )
                .await;
            let status_url = first.map(|j| format!("/hooks/{token}/jobs/{j}"));
            (StatusCode::ACCEPTED, Json(Accepted { jobs, status_url })).into_response()
        }
        Err(e) => {
            record(&state, &w, DeliveryOutcome::Failed, &e.message, None, tag, &ip_text).await;
            e.into_response()
        }
    }
}

/// The audit target of a webhook.
struct EntityRefFor<'a>(&'a Webhook);

impl EntityRefFor<'_> {
    fn entity(&self) -> forge_core::EntityRef {
        match self.0.target {
            WebhookTarget::Service { id } => forge_core::EntityRef::new(forge_core::EntityKind::Service, id),
            // Stacks have no entity of their own: the workspace.
            WebhookTarget::Stack { .. } => {
                forge_core::EntityRef::new(forge_core::EntityKind::Workspace, self.0.workspace_id)
            }
        }
    }
}

/// Deploys the target as `caller` through the same paths as the console.
async fn deploy(
    state: &WorkloadsState,
    caller: &crate::auth::Caller,
    w: &Webhook,
    tag: Option<&str>,
) -> Result<Vec<Job>, crate::error::ApiError> {
    match w.target {
        WebhookTarget::Service { id } => {
            let app = super::services::load_own(state, id).await?;

            // A rollout saves the new tag once it is live, so there is
            // nothing to put back when it is refused or fails.
            if state.deploy.follows_strategy(&app).await? {
                let change = tag.map_or(ImageChange::Keep, |t| ImageChange::Tag(t.to_owned()));
                let by = super::services::Approvals::Earlier;

                return super::services::roll_out(state, caller, &app, &change, by, DeploySource::Webhook).await;
            }

            let Some(t) = tag else {
                let (_, Json(jobs)) = super::services::deploy_service(
                    state,
                    caller,
                    id,
                    super::services::Approvals::Earlier,
                    DeploySource::Webhook,
                )
                .await?;
                return Ok(jobs);
            };

            caller.authorize(forge_core::Action::Deploy, super::services::svc_ref(id)).await?;

            // Before the new tag is saved: a running rollout reads the definition.
            state.deploy.refuse_during_rollout(id).await?;
            state.webhooks.set_tag(&app, t).await?;

            // Compensating, not atomic: the deploy reads the stored spec, so
            // the new image is saved first; when the deploy fails, the old
            // spec is put back so a refused delivery changes nothing.
            match super::services::deploy_service(
                state,
                caller,
                id,
                super::services::Approvals::Earlier,
                DeploySource::Webhook,
            )
            .await
            {
                Ok((_, Json(jobs))) => {
                    caller
                        .audit(
                            super::services::AUDIT_UPDATE,
                            &super::services::svc_ref(id),
                            Some(app.workspace_id),
                            json!({ "service": app.name, "tag": t, "via": "webhook" }),
                        )
                        .await;
                    Ok(jobs)
                }
                Err(e) => {
                    if let Err(r) = state.webhooks.restore(&app).await {
                        tracing::error!(service = %id, error = %r, "restoring the image after a failed webhook deploy failed");
                    }

                    Err(e)
                }
            }
        }
        WebhookTarget::Stack { id } => {
            // A tag becomes the stack's `FORGE_TAG` (a new revision), which
            // the compose file uses where it wants it (issue #95).
            let previous = match tag {
                Some(t) => Some(super::stacks::set_tag(&state.stacks, caller, id, Some(t)).await?),
                None => None,
            };

            let input = super::stacks::DeployInput { revision: None, services: Vec::new(), pull: true };

            // Compensating, not atomic: when the deploy is refused, the
            // previous `FORGE_TAG` is put back so the stack runs as before.
            match super::stacks::deploy_stack(&state.stacks, caller, id, input, DeploySource::Webhook).await {
                Ok((_, Json(jobs))) => Ok(jobs),
                Err(e) => {
                    if let Some(prev) = previous
                        && let Err(r) = super::stacks::set_tag(&state.stacks, caller, id, prev.as_deref()).await
                    {
                        tracing::error!(stack = %id, error = %r.message, "restoring FORGE_TAG after a failed webhook deploy failed");
                    }

                    Err(e)
                }
            }
        }
    }
}

pub async fn job(
    State(state): State<WorkloadsState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Path((token, job)): Path<(String, JobId)>,
) -> Response {
    let ip = crate::client_addr::client_ip(&headers, peer, &state.config.trusted_proxies());
    if !state.webhooks.allow_ip(ip) {
        return answer(StatusCode::TOO_MANY_REQUESTS, "too many requests");
    }

    let w = match state.webhooks.by_token(&token).await {
        Ok(Some(w)) => w,
        Ok(None) => return answer(StatusCode::NOT_FOUND, "no such webhook"),
        Err(e) => {
            tracing::error!(error = %e, "webhook lookup failed");
            return answer(StatusCode::SERVICE_UNAVAILABLE, "try again later");
        }
    };

    match state.webhooks.job_status(&w, job).await {
        Ok(v) => Json(v).into_response(),
        Err(forge_core::DomainError::NotFound(_)) => answer(StatusCode::NOT_FOUND, "no such job for this webhook"),
        Err(e) => {
            tracing::error!(webhook = %w.id, error = %e, "webhook job status failed");
            answer(StatusCode::SERVICE_UNAVAILABLE, "try again later")
        }
    }
}
