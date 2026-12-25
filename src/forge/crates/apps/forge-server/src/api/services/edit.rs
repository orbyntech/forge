//! Creating, updating and revealing a service definition.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::Service;
use forge_core::ports::{ServiceRepository, TenancyRepository};
use forge_core::{Action, DomainError, ServiceId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// A service's editable fields (see [`crate::service_spec::AppInput`]).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct AppInput(pub crate::service_spec::AppInput);

/// The 409 message when a service changed after the editor loaded it.
pub(crate) const CHANGED_SINCE_OPENED: &str =
    "this service changed since you opened it; reload to see the latest version";

/// Applies `input` to `app` (new or existing), sealing secrets, and validates.
pub(crate) fn apply(
    state: &WorkloadsState,
    app: &mut Service,
    ns_slug: &str,
    input: crate::service_spec::AppInput,
) -> ApiResult<()> {
    crate::service_spec::apply_input(&state.envelope, state.clock.now(), app, ns_slug, input).map_err(|e| match e {
        forge_core::DomainError::Invalid(m) => ApiError::bad_request(m),
        other => other.into(),
    })
}

pub async fn create(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Json(AppInput(input)): Json<AppInput>,
) -> ApiResult<(StatusCode, Json<Service>)> {
    let ns_id = input.environment_id.ok_or_else(|| ApiError::bad_request("environment_id is required"))?;
    caller.authorize(Action::Deploy, ns_ref(ns_id)).await?;
    let ns = state.store.get_environment(ns_id).await.map_err(|_| ApiError::not_found("environment not found"))?;
    let name = input.name.clone().unwrap_or_default().trim().to_lowercase();
    if !forge_catalog::apps::valid_slug(&name, 40) {
        return Err(ApiError::bad_request("name: lowercase letters, digits and dashes (max 40)"));
    }

    if state.store.list_services(Some(ns_id)).await?.iter().any(|a| a.name == name) {
        return Err(ApiError::conflict(format!("`{name}` already exists in this environment")));
    }

    let now = state.clock.now();
    let mut app = Service {
        id: ServiceId::new(),
        workspace_id: ns.workspace_id,
        environment_id: ns_id,
        name,
        runtime: forge_core::model::ServiceRuntime::from_name(""),
        spec: Value::Null,
        env: vec![],
        created_by: caller.principal(),
        created_at: now,
        updated_at: now,
        version: 0,
        source: String::new(),
        secrets_changed_at: None,
        adopted_from: None,
        adopted_id: None,
    };
    let items = crate::service_spec::new_vault_items(None, &input.secret_files);
    super::vault::authorize_item_names(&state, &caller, ns.workspace_id, &items, "service.create").await?;
    apply(&state, &mut app, &forge_nodes::names::environment_slug(&ns.name), input)?;
    state.swarm.check_runtime(ns.id, app.runtime.as_str()).await?;

    if state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        // The whole Swarm definition is checked now, not first at deploy.
        crate::jobs::swarm_service::binds_of(&app).map_err(ApiError::bad_request)?;
    }

    state.store.put_service(&app).await?;
    state.deploy.follow_when_routed(app.id).await?;

    // Nodes learn which services' logs they collect from the maps.
    state.analytics_maps.nudge();
    caller
        .audit(
            forge_core::audit_actions::SERVICE_CREATE,
            &ns_ref(ns_id),
            Some(app.workspace_id),
            json!({ "service": app.name, "runtime": app.runtime, "vault_items": items }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(app)))
}

pub async fn update(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(AppInput(input)): Json<AppInput>,
) -> ApiResult<Json<Service>> {
    let mut app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, ns_ref(app.environment_id)).await?;
    let ns_slug = app.spec.get("environment").and_then(Value::as_str).unwrap_or_default().to_owned();

    // The editor sends the version it loaded; a mismatch means someone
    // saved in between, and their change must not be lost silently.
    let expected = input.version;

    if expected.is_some_and(|v| v != app.version) {
        return Err(ApiError::conflict(CHANGED_SINCE_OPENED));
    }

    let items = crate::service_spec::new_vault_items(Some(&app.spec), &input.secret_files);
    super::vault::authorize_item_names(&state, &caller, app.workspace_id, &items, AUDIT_UPDATE).await?;
    let input = input.keeping_unmentioned(&app);
    apply(&state, &mut app, &ns_slug, input)?;
    state.swarm.check_runtime(app.environment_id, app.runtime.as_str()).await?;

    if state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        // The whole Swarm definition is checked now, not first at deploy.
        crate::jobs::swarm_service::binds_of(&app).map_err(ApiError::bad_request)?;
    }

    match expected {
        Some(v) => {
            if !state.store.update_service_if(&app, v).await? {
                return Err(ApiError::conflict(CHANGED_SINCE_OPENED));
            }

            app.version = v + 1;
        }
        None => {
            state.store.put_service(&app).await?;
            app.version += 1;
        }
    }

    // Nodes learn which services' logs they collect from the maps.
    state.analytics_maps.nudge();

    let keys: Vec<&str> = app.env.iter().map(|e| e.key.as_str()).collect();
    caller
        .audit(
            AUDIT_UPDATE,
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({ "service": app.name, "env_keys": keys, "vault_items": items }),
        )
        .await;

    Ok(Json(app))
}

/// A revealed service variable.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct RevealedEnv {
    pub key: String,
    pub value: String,
}

/// `POST /services/{id}/env/{key}/reveal`: the plain value of a sealed
/// variable. Needs `secret.read` on the environment (platform and workspace
/// admins, fresh MFA); refused with an API key. Every reveal and refusal is
/// audited; the value is never logged.
pub async fn reveal_env(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path((id, key)): Path<(ServiceId, String)>,
) -> ApiResult<Json<RevealedEnv>> {
    let app = load_own(&state, id).await?;
    let target = ns_ref(app.environment_id);
    let detail = json!({ "service": app.name, "key": key });

    if caller.via_api_key() {
        let why = "secrets cannot be revealed with an API key";
        caller.audit_denied(AUDIT_REVEAL_ENV, &target, Some(app.workspace_id), why).await;

        return Err(ApiError::forbidden(why));
    }

    caller.authorize(Action::SecretRead, target.clone()).await?;

    let Some(var) = app.env.iter().find(|e| e.key == key) else {
        return Err(ApiError::not_found("the service has no such variable"));
    };

    let value = match (&var.sealed, var.secret) {
        (Some(sealed), true) => {
            let plain =
                state.envelope.open(sealed, &crate::jobs::app::env_aad(app.id, &key)).map_err(DomainError::internal)?;
            String::from_utf8(plain).map_err(|_| ApiError::conflict("the stored value is not text"))?
        }
        // A plain variable is shown in the editor already.
        _ => var.value.clone().unwrap_or_default(),
    };

    caller.audit(AUDIT_REVEAL_ENV, &target, Some(app.workspace_id), detail).await;

    Ok(Json(RevealedEnv { key, value }))
}

/// `GET /services/{id}/privileged-approvals`: per node, who approved the
/// service's privileged settings, when, whether a second factor was verified,
/// and whether the approval still counts (so a webhook or watched tag may deploy it).
pub async fn privileged_approvals(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<Vec<crate::privileged_approval::NodeApproval>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;

    Ok(Json(
        crate::privileged_approval::list(&state.store, &app, &super::deploy::approval_rules(&state, &caller)).await?,
    ))
}
