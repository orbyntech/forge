//! Deploy webhooks (D-159), managed in the console and API: list and
//! deliveries (`view`), create, change, rotate and remove (`webhook.manage`,
//! MFA, plus the right to deploy the target). The token and secret appear
//! once, in the create and rotate answers.
//!
//! A webhook may run as a service account (`run_as`): naming one needs
//! `access.manage`; making one for the webhook (`create_service_account`)
//! also needs `user.manage` and every action it is given at the target's
//! scope, as assigning a profile does.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_api_types::webhook::WebhookBody;
use forge_core::webhooks::{Delivery, Webhook, WebhookTarget};
use forge_core::{Action, EntityKind, EntityRef, UserId, WebhookId, WorkspaceId};
use forge_identity::webhook_run_as::{NewRunAs, Provisioned};
use serde_json::json;

use crate::api::areas::{AccessState, WorkloadsState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};
use crate::webhooks::{Minted, WebhookInput};

pub const AUDIT_CREATE: &str = "webhook.create";
pub const AUDIT_UPDATE: &str = "webhook.update";
pub const AUDIT_ROTATE: &str = "webhook.rotate";
pub const AUDIT_DELETE: &str = "webhook.delete";

fn input(b: &WebhookBody, run_as: Option<UserId>) -> WebhookInput {
    WebhookInput {
        name: b.name.clone(),
        target: b.target,
        signature: b.signature,
        tag_pattern: b.tag_pattern.clone(),
        enabled: b.enabled,
        run_as,
    }
}

/// The creator must be able to deploy the target: a delivery runs as them.
async fn authorize_target(state: &WorkloadsState, caller: &Caller, target: WebhookTarget) -> ApiResult<WorkspaceId> {
    match target {
        WebhookTarget::Service { id } => {
            let app = super::services::load_own(state, id).await?;
            caller.authorize(Action::Deploy, super::services::svc_ref(id)).await?;
            Ok(app.workspace_id)
        }
        WebhookTarget::Stack { id } => {
            let stack = super::stacks::load(&state.stacks, id).await?;
            caller.authorize(Action::StackManage, super::stacks::ns_ref(stack.environment_id)).await?;
            Ok(stack.workspace_id)
        }
    }
}

/// The narrowest scope a webhook's own service account is given: the
/// service, or the environment of the stack (stacks have no entity of their
/// own; `stack.manage` is decided at their environment).
async fn target_scope(state: &WorkloadsState, target: WebhookTarget) -> ApiResult<EntityRef> {
    match target {
        WebhookTarget::Service { id } => Ok(super::services::svc_ref(id)),
        WebhookTarget::Stack { id } => {
            let stack = super::stacks::load(&state.stacks, id).await?;
            Ok(super::stacks::ns_ref(stack.environment_id))
        }
    }
}

/// Who a webhook will run as, after the caller's rights are checked.
enum RunAs {
    /// The creator (`run_as` unset).
    Creator,
    /// An existing service account.
    Existing(UserId),
    /// A new service account for this webhook, given the webhook role at
    /// this scope.
    New(EntityRef),
}

/// Checks the caller may have the webhook run as `body` asks.
async fn plan_run_as(state: &WorkloadsState, caller: &Caller, ws: WorkspaceId, body: &WebhookBody) -> ApiResult<RunAs> {
    match (body.run_as, body.create_service_account) {
        (None, false) => Ok(RunAs::Creator),
        (Some(_), true) => Err(ApiError::bad_request("give run_as or create_service_account, not both")),
        (Some(id), false) => {
            caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
            state.webhook_run_as.check(id).await?;
            Ok(RunAs::Existing(id))
        }
        (None, true) => {
            if caller.via_api_key() {
                return Err(ApiError::forbidden(
                    "service accounts are created in the console or the CLI, not with an API key",
                ));
            }

            let scope = target_scope(state, body.target).await?;
            caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
            caller.authorize(Action::UserManage, scope.clone()).await?;
            caller.require_mfa(forge_core::audit_actions::ACCESS_ASSIGN, &scope).await?;
            Ok(RunAs::New(scope))
        }
    }
}

/// Makes the webhook's own service account (for [`RunAs::New`]): only
/// with every action of its profile held by the caller at the scope.
async fn provision(
    state: &WorkloadsState,
    caller: &Caller,
    body: &WebhookBody,
    scope: EntityRef,
) -> ApiResult<Provisioned> {
    let (_, actions) = state.webhook_run_as.profile().await?;
    let missing = super::access::missing(caller, &actions, &scope).await;

    if !missing.is_empty() {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_ASSIGN,
                &scope,
                None,
                "the caller lacks actions of the webhook role at the target",
            )
            .await;
        let names: Vec<&str> = missing.iter().map(|a| a.as_str()).collect();

        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            crate::error_codes::ESCALATION,
            format!("you can only hand out what you hold here; missing: {}", names.join(", ")),
        ));
    }

    let by = caller.principal();
    let req = NewRunAs { webhook_name: body.name.trim(), owner: caller.session.user.id, by: &by, scope };

    Ok(state.webhook_run_as.provision(&req).await?)
}

/// Audits the account [`provision`] made and its one assignment.
async fn audit_provisioned(caller: &Caller, ws: WorkspaceId, p: &Provisioned) {
    caller
        .audit(
            forge_core::audit_actions::SERVICE_ACCOUNT_CREATE,
            &EntityRef::new(EntityKind::User, p.user.id),
            Some(ws),
            json!({ "name": p.user.username, "owner": p.account.owner_id, "for": "webhook" }),
        )
        .await;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_ASSIGN,
            &p.assignment.scope,
            None,
            json!({ "assignment": p.assignment.id, "user": p.user.id, "profile": p.profile.id, "profile_name": p.profile.name, "revision": p.profile.revision, "expires_at": null }),
        )
        .await;
}

/// Who the webhook runs as once `plan` is carried out; a new account is
/// made under the access lock, like any assignment.
async fn carry_out(
    state: &WorkloadsState,
    access: &AccessState,
    caller: &Caller,
    body: &WebhookBody,
    plan: RunAs,
) -> ApiResult<(Option<UserId>, Option<Provisioned>)> {
    match plan {
        RunAs::Creator => Ok((None, None)),
        RunAs::Existing(id) => Ok((Some(id), None)),
        RunAs::New(scope) => {
            let _serial = access.access_lock.lock().await;
            let p = provision(state, caller, body, scope).await?;
            Ok((Some(p.user.id), Some(p)))
        }
    }
}

pub async fn list(State(state): State<WorkloadsState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<Webhook>>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    Ok(Json(state.webhooks.repo.list_webhooks(ws).await?))
}

pub async fn create(
    State(state): State<WorkloadsState>,
    State(access): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(body): Json<forge_api_types::webhook::WebhookBody>,
) -> ApiResult<(StatusCode, Json<Minted>)> {
    caller.authorize(Action::WebhookManage, EntityRef::workspace(ws)).await?;
    let target_ws = authorize_target(&state, &caller, body.target).await?;
    if target_ws != ws {
        return Err(ApiError::bad_request("the target belongs to another workspace"));
    }

    let plan = plan_run_as(&state, &caller, ws, &body).await?;
    let (run_as, made) = carry_out(&state, &access, &caller, &body, plan).await?;

    // Compensated, not atomic: a service account made for the webhook is
    // withdrawn (disabled, its assignment removed) when the webhook itself
    // cannot be stored.
    let minted = match state.webhooks.create(ws, &caller.principal(), input(&body, run_as)).await {
        Ok(m) => m,
        Err(e) => {
            if let Some(p) = &made {
                state.webhook_run_as.withdraw(p).await;
            }

            return Err(e.into());
        }
    };

    if let Some(p) = &made {
        audit_provisioned(&caller, ws, p).await;
    }

    let w = &minted.webhook;
    caller
        .audit(
            AUDIT_CREATE,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "id": w.id, "name": w.name, "target": w.target, "signature": w.signature, "run_as": w.run_as }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(minted)))
}

/// Loads a webhook the caller may change. One that runs as a service
/// account also needs `access.manage`: whoever holds its URL acts as it.
async fn owned(state: &WorkloadsState, caller: &Caller, id: WebhookId) -> ApiResult<Webhook> {
    let w = state.webhooks.get(id).await?;
    caller.authorize(Action::WebhookManage, EntityRef::workspace(w.workspace_id)).await?;
    authorize_target(state, caller, w.target).await?;

    if w.run_as.is_some() {
        caller.authorize(Action::AccessManage, EntityRef::workspace(w.workspace_id)).await?;
    }

    Ok(w)
}

pub async fn update(
    State(state): State<WorkloadsState>,
    State(access): State<AccessState>,
    caller: Caller,
    Path(id): Path<WebhookId>,
    Json(body): Json<forge_api_types::webhook::WebhookBody>,
) -> ApiResult<Json<Webhook>> {
    let w = owned(&state, &caller, id).await?;
    let plan = plan_run_as(&state, &caller, w.workspace_id, &body).await?;
    let (run_as, made) = carry_out(&state, &access, &caller, &body, plan).await?;

    // Compensated, not atomic: as in `create`.
    let updated = match state.webhooks.update(id, &caller.principal(), input(&body, run_as)).await {
        Ok(u) => u,
        Err(e) => {
            if let Some(p) = &made {
                state.webhook_run_as.withdraw(p).await;
            }

            return Err(e.into());
        }
    };

    if let Some(p) = &made {
        audit_provisioned(&caller, w.workspace_id, p).await;
    }

    caller
        .audit(
            AUDIT_UPDATE,
            &EntityRef::workspace(w.workspace_id),
            Some(w.workspace_id),
            json!({ "id": id, "enabled": updated.enabled, "tag_pattern": updated.tag_pattern, "run_as": updated.run_as }),
        )
        .await;

    Ok(Json(updated))
}

pub async fn rotate(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<WebhookId>,
) -> ApiResult<Json<Minted>> {
    let w = owned(&state, &caller, id).await?;
    let minted = state.webhooks.rotate(id, &caller.principal()).await?;
    caller.audit(AUDIT_ROTATE, &EntityRef::workspace(w.workspace_id), Some(w.workspace_id), json!({ "id": id })).await;

    Ok(Json(minted))
}

pub async fn delete(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<WebhookId>,
) -> ApiResult<StatusCode> {
    let w = owned(&state, &caller, id).await?;
    state.webhooks.delete(id).await?;
    caller
        .audit(
            AUDIT_DELETE,
            &EntityRef::workspace(w.workspace_id),
            Some(w.workspace_id),
            json!({ "id": id, "name": w.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn deliveries(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<WebhookId>,
) -> ApiResult<Json<Vec<Delivery>>> {
    let w = state.webhooks.get(id).await?;
    caller.authorize(Action::View, EntityRef::workspace(w.workspace_id)).await?;

    Ok(Json(state.webhooks.repo.list_deliveries(id, forge_core::webhooks::DELIVERIES_KEPT).await?))
}
