//! Converting a service to a stack and deleting it.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::ports::ServiceRepository;
use forge_core::{Action, ServerId, ServiceId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// Audit action of [`convert_to_stack`].
pub const AUDIT_CONVERT: &str = "service.convert_to_stack";

/// Body of `POST /services/{id}/convert-to-stack`.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertInput {
    /// Stack name (default: the service's name).
    #[serde(default)]
    pub name: Option<String>,
    /// Node the stack is created on (default: the one node the service is
    /// placed on).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server_id: Option<ServerId>,
    /// Only show the compose file and the variable names; create nothing.
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /services/{id}/convert-to-stack`: creates a compose stack from a
/// container service (issue #88). Every variable, sealed ones included,
/// moves into the stack's sealed `.env` on the server. Nothing is deployed
/// and the service stays. Needs `deploy` on the service, `stack.manage` on
/// its environment and, when it has sealed variables, `secret.read` (fresh
/// MFA, not with an API key), since stack managers can edit the `.env`.
pub async fn convert_to_stack(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<ConvertInput>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let app = load_own(&state, id).await?;
    let target = ns_ref(app.environment_id);
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    // A dry run shows names and the compose file (values stay `${KEY}`).
    if input.dry_run {
        let name = input.name.clone().unwrap_or_else(|| app.name.clone());
        let (content, env) = crate::service_convert::stack_of(&app, &state.envelope, &name)?;
        let sealed: Vec<&String> = app.env.iter().filter(|e| e.secret).map(|e| &e.key).collect();

        return Ok((
            StatusCode::OK,
            Json(
                json!({ "stack": name, "compose": content, "variables": env.keys().collect::<Vec<_>>(), "sealed": sealed }),
            ),
        ));
    }

    if app.env.iter().any(|e| e.secret) {
        if caller.via_api_key() {
            let why = "a service with sealed variables cannot be converted with an API key";
            caller.audit_denied(AUDIT_CONVERT, &target, Some(app.workspace_id), why).await;

            return Err(ApiError::forbidden(why));
        }

        caller.authorize(Action::SecretRead, target.clone()).await?;
    }

    let server = match input.server_id {
        Some(s) => s,
        None => match state.store.list_instances(id).await?.as_slice() {
            [one] => one.server_id,
            [] => return Err(ApiError::bad_request("the service is on no node; choose the stack's node (server_id)")),
            _ => {
                return Err(ApiError::bad_request(
                    "the service is on several nodes; choose the stack's node (server_id)",
                ));
            }
        },
    };

    let name = input.name.unwrap_or_else(|| app.name.clone());
    let (content, env) = crate::service_convert::stack_of(&app, &state.envelope, &name)?;
    let detail = crate::service_convert::audit_detail(&app, &name, &env);
    let create = super::stacks::CreateInput {
        environment_id: app.environment_id,
        server_id: server,
        name,
        content,
        env: None,
        dir: None,
        note: Some(format!("converted from service {}", app.name)),
    };
    let (stack, p) =
        super::stacks::create_stack(&state.stacks, &caller, create, forge_core::stacks::StackKind::Compose, env)
            .await?;
    caller.audit(AUDIT_CONVERT, &target, Some(app.workspace_id), detail).await;

    Ok((StatusCode::CREATED, Json(json!({ "stack": stack, "preview": crate::stacks::preview(&p) }))))
}

pub async fn delete(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<StatusCode> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, ns_ref(app.environment_id)).await?;

    // A Swarm service must be removed from the swarm first.
    if let Some(cluster) = state.swarm.swarm_of_environment(app.environment_id).await? {
        for slot in ["", "a", "b"] {
            let op = forge_catalog::swarm::SwarmOp::ServiceStatus { service_id: app.id.to_string(), slot: slot.into() };
            let status: forge_catalog::swarm::SwarmServiceStatus =
                serde_json::from_value(state.swarm.run(cluster, &caller.principal().to_string(), &op).await?)
                    .map_err(forge_core::DomainError::internal)?;

            if status.exists {
                return Err(ApiError::conflict("remove the service from the swarm first"));
            }
        }
    }

    let instances = state.store.list_instances(id).await?;
    if instances.iter().any(|i| i.status != forge_core::model::InstanceStatus::Pending) {
        return Err(ApiError::conflict("remove the service from its nodes first"));
    }

    // Prepared placements may hold an automatic file root (F-05).
    let actor = caller.principal().to_string();

    for i in &instances {
        crate::app_roots::remove(&state.store, state.audit.as_ref(), &actor, &app, i.server_id).await?;
    }

    state.store.delete_service(id).await?;
    state.health.health_secrets.forget(id);

    // Best effort: a stale record names a job of a service that is gone, which
    // `covering` never matches (it checks the service id).
    if let Err(e) = crate::privileged_approval::forget(&state.store, id).await {
        tracing::warn!(service = %id, error = %e, "forgetting the privileged approvals failed");
    }

    caller
        .audit(
            forge_core::audit_actions::SERVICE_DELETE,
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({ "service": app.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
