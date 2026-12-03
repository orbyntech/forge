//! Services: what runs (service, job or container), its environment and
//! the nodes it runs on.
//!
//! * `GET/POST /api/v1/services`, `GET/PUT/DELETE /api/v1/services/{id}`
//! * `PUT /api/v1/services/{id}/instances` — placements `[{server_id, role}]`
//! * `POST /api/v1/services/{id}/deploy` — deploy to every placement
//! * `POST /api/v1/services/{id}/instances/{server_id}/actions` — `{action, tail?}`
//!
//! `deploy` on the environment is required to change or run a service;
//! placing it on a node also needs `server.manage` there. Secret variables
//! are sealed at rest and never returned.

use std::collections::HashSet;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::model::{Job, JobStatus, Service, ServiceInstance};
use forge_core::ports::{
    InstallationRepository, JobRepository, ServerRepository, ServiceRepository, TenancyRepository,
};
use forge_core::{Action, DomainError, EntityKind, EntityRef, EnvironmentId, ServerId, ServiceId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::app::build_spec;
use crate::state::AppState;

/// A service as an authorization resource. Its parents are its environment
/// and the workspace, so grants there cover it too (#13).
/// Audit name of a service change.
pub(crate) const AUDIT_UPDATE: &str = "service.update";
/// Audit action of revealing a sealed service variable.
pub(crate) const AUDIT_REVEAL_ENV: &str = "service.env_reveal";

pub(crate) fn svc_ref(id: ServiceId) -> EntityRef {
    EntityRef::new(forge_core::EntityKind::Service, id)
}

pub(crate) fn ns_ref(id: EnvironmentId) -> EntityRef {
    EntityRef::new(EntityKind::Environment, id)
}

#[derive(Debug, Serialize)]
pub struct AppView {
    #[serde(flatten)]
    pub app: Service,
    pub instances: Vec<ServiceInstance>,
    /// The caller may deploy, start, stop and restart it (`deploy` on its
    /// environment). A hint for the console; every action is still authorized.
    pub can_deploy: bool,
    /// Where **Open console** goes: the service's console link resolved to
    /// an ingress host name, else to each node's address. Only `GET
    /// /services/{id}` fills it; empty without a console link.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub console_urls: Vec<crate::service_console::ConsoleUrl>,
    /// Where **Open shell** goes on each node the caller may open one on
    /// (a hint; the shell endpoints authorize). Only `GET /services/{id}`
    /// fills it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shell_targets: Vec<crate::service_console::ShellTarget>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    /// Only services in this cluster's environments.
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<forge_core::ClusterId>,
}

pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<AppView>>> {
    let (apps, instances) = match (q.cluster_id, q.environment_id) {
        (Some(cluster), None) => state.store.list_cluster_services(cluster).await?,
        (_, ns) => (state.store.list_services(ns).await?, state.store.list_all_instances(ns).await?),
    };

    // Authorize once per environment, not once per service.
    let mut environments: Vec<EnvironmentId> = apps.iter().map(|a| a.environment_id).collect();
    environments.sort_unstable();
    environments.dedup();
    let refs: Vec<EntityRef> = environments.iter().map(|n| ns_ref(*n)).collect();
    let views = caller.can_many(Action::View, refs.clone()).await;
    let deploys = caller.can_many(Action::Deploy, refs).await;
    let allowed: std::collections::HashSet<EnvironmentId> =
        environments.iter().zip(&views).filter(|(_, ok)| **ok).map(|(n, _)| *n).collect();
    let deployable: std::collections::HashSet<EnvironmentId> =
        environments.iter().zip(&deploys).filter(|(_, ok)| **ok).map(|(n, _)| *n).collect();

    // A grant on a single service (#13): services in environments the caller
    // cannot see are checked one by one, in one batch.
    let single: Vec<ServiceId> = apps.iter().filter(|a| !allowed.contains(&a.environment_id)).map(|a| a.id).collect();
    let single_refs: Vec<EntityRef> = single.iter().map(|id| svc_ref(*id)).collect();
    let single_views = caller.can_many(Action::View, single_refs.clone()).await;
    let single_deploys = caller.can_many(Action::Deploy, single_refs).await;
    let app_allowed: std::collections::HashSet<ServiceId> =
        single.iter().zip(&single_views).filter(|(_, ok)| **ok).map(|(a, _)| *a).collect();
    let app_deployable: std::collections::HashSet<ServiceId> =
        single.iter().zip(&single_deploys).filter(|(_, ok)| **ok).map(|(a, _)| *a).collect();

    // Placements in one query (or one per app for a single environment view).
    let mut by_app: std::collections::HashMap<ServiceId, Vec<forge_core::model::ServiceInstance>> =
        std::collections::HashMap::new();

    for i in instances {
        by_app.entry(i.service_id).or_default().push(i);
    }

    Ok(Json(
        apps.into_iter()
            .filter(|a| allowed.contains(&a.environment_id) || app_allowed.contains(&a.id))
            .map(|app| {
                let instances = by_app.remove(&app.id).unwrap_or_default();
                let can_deploy = deployable.contains(&app.environment_id) || app_deployable.contains(&app.id);
                AppView { app, instances, can_deploy, console_urls: Vec::new(), shell_targets: Vec::new() }
            })
            .collect(),
    ))
}

pub(crate) async fn load(state: &AppState, id: ServiceId) -> ApiResult<Service> {
    state.store.get_service(id).await?.ok_or_else(|| ApiError::not_found("service not found"))
}

/// Runtime of services registered by a compose stack (issue #7).
pub use forge_catalog::stacks::STACK_RUNTIME;

/// Like [`load`], for changes: services that belong to a compose stack are
/// managed through the stack, never directly.
pub(crate) async fn load_own(state: &AppState, id: ServiceId) -> ApiResult<Service> {
    let app = load(state, id).await?;
    if app.runtime == STACK_RUNTIME {
        let stack = app.spec.get("stack").and_then(Value::as_str).unwrap_or_default();
        return Err(ApiError::conflict(format!(
            "`{}` belongs to the compose stack `{stack}`; change it from the stack",
            app.name
        )));
    }

    Ok(app)
}

pub async fn get(State(state): State<AppState>, caller: Caller, Path(id): Path<ServiceId>) -> ApiResult<Json<AppView>> {
    let app = load(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;
    let instances = state.store.list_instances(id).await?;
    let can_deploy = caller.can(Action::Deploy, svc_ref(app.id)).await;
    let console_urls = crate::service_console::console_urls(&state, &app, &instances).await?;
    let shell_targets = crate::service_console::shell_targets(&state, &caller, &app, &instances).await?;

    Ok(Json(AppView { app, instances, can_deploy, console_urls, shell_targets }))
}

/// A service's editable fields (see [`crate::service_spec::AppInput`]).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct AppInput(pub crate::service_spec::AppInput);

/// The 409 message when a service changed after the editor loaded it.
pub(crate) const CHANGED_SINCE_OPENED: &str =
    "this service changed since you opened it; reload to see the latest version";

/// Applies `input` to `app` (new or existing), sealing secrets, and validates.
pub(crate) fn apply(
    state: &AppState,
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
    State(state): State<AppState>,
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
        runtime: String::new(),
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
    apply(&state, &mut app, &crate::names::environment_slug(&ns.name), input)?;
    state.swarm.check_runtime(ns.id, &app.runtime).await?;

    if state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        // The whole Swarm definition is checked now, not first at deploy.
        crate::jobs::swarm_service::binds_of(&app).map_err(ApiError::bad_request)?;
    }

    state.store.put_service(&app).await?;

    // Nodes learn which services' logs they collect from the maps.
    state.analytics_maps.nudge();
    caller
        .audit(
            "service.create",
            &ns_ref(ns_id),
            Some(app.workspace_id),
            json!({ "service": app.name, "runtime": app.runtime, "vault_items": items }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(app)))
}

pub async fn update(
    State(state): State<AppState>,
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
    apply(&state, &mut app, &ns_slug, input)?;
    state.swarm.check_runtime(app.environment_id, &app.runtime).await?;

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
    State(state): State<AppState>,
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
/// service's privileged settings with MFA, when, and whether the definition
/// still matches (so a webhook or watched tag may deploy it).
pub async fn privileged_approvals(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<Vec<crate::privileged_approval::NodeApproval>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;

    Ok(Json(crate::privileged_approval::list(&state.store, &app).await?))
}

/// Body of `PUT /services/{id}/watch`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchInput {
    /// Minutes between registry checks, 5 to 1440.
    pub interval_minutes: u32,
    /// Redeploy only inside this daily window, `HH:MM-HH:MM` UTC.
    #[serde(default)]
    pub window: Option<String>,
}

/// `GET /services/{id}/watch`: the service's watched tag, or `null`.
pub async fn get_watch(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<Option<crate::tag_watch::Watch>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;

    Ok(Json(crate::tag_watch::get(&state.store, id).await?))
}

/// `PUT /services/{id}/watch`: follow the image's tag (issue #94). The
/// server checks the registry every `interval_minutes` and redeploys when
/// the digest changes, as the caller (`deploy` on the service).
pub async fn set_watch(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<WatchInput>,
) -> ApiResult<Json<crate::tag_watch::Watch>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    let image = app.spec.get("image").and_then(Value::as_str).unwrap_or_default();
    let known = state.registries.for_image(app.workspace_id, image).await?.is_some();
    crate::tag_watch::check(&app, input.interval_minutes, known).map_err(ApiError::bad_request)?;
    let window =
        input.window.as_deref().map(crate::tag_watch::Window::parse).transpose().map_err(ApiError::bad_request)?;

    // A changed setting keeps the digest seen so far: no deploy for it.
    let previous = crate::tag_watch::get(&state.store, id).await?;
    let w = crate::tag_watch::Watch {
        interval_minutes: input.interval_minutes,
        window,
        by: caller.principal(),
        digest: previous.as_ref().and_then(|p| p.digest.clone()),
        checked_at: None,
        last_error: None,
        pending: false,
        deployed_digest: previous.as_ref().and_then(|p| p.deployed_digest.clone()),
        triggered: previous.as_ref().and_then(|p| p.triggered.clone()),
        result: None,
        failures: 0,
        triggered_jobs: Vec::new(),
        deploy_failures: 0,
    };
    crate::tag_watch::put(&state.store, id, &w, state.clock.now()).await?;
    caller
        .audit(
            crate::tag_watch::AUDIT_SET,
            &svc_ref(app.id),
            Some(app.workspace_id),
            json!({ "service": app.name, "image": image, "interval_minutes": w.interval_minutes, "window": input.window }),
        )
        .await;

    Ok(Json(w))
}

/// `DELETE /services/{id}/watch`: stop following the tag.
pub async fn delete_watch(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<StatusCode> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;
    crate::tag_watch::remove(&state.store, id).await?;
    caller
        .audit(crate::tag_watch::AUDIT_OFF, &svc_ref(app.id), Some(app.workspace_id), json!({ "service": app.name }))
        .await;

    Ok(StatusCode::NO_CONTENT)
}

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
    State(state): State<AppState>,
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
        super::stacks::create_stack(&state, &caller, create, forge_core::stacks::StackKind::Compose, env).await?;
    caller.audit(AUDIT_CONVERT, &target, Some(app.workspace_id), detail).await;

    Ok((StatusCode::CREATED, Json(json!({ "stack": stack, "preview": crate::stacks::preview(&p) }))))
}

pub async fn delete(State(state): State<AppState>, caller: Caller, Path(id): Path<ServiceId>) -> ApiResult<StatusCode> {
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
    if instances.iter().any(|i| i.status != "pending") {
        return Err(ApiError::conflict("remove the service from its nodes first"));
    }

    // Prepared placements may hold an automatic file root (F-05).
    let actor = caller.principal().to_string();

    for i in &instances {
        crate::app_roots::remove(&state.store, state.audit.as_ref(), &actor, &app, i.server_id).await?;
    }

    state.store.delete_service(id).await?;
    state.health_secrets.forget(id);

    // Best effort: a stale record names a job of a service that is gone, which
    // `covering` never matches (it checks the service id).
    if let Err(e) = crate::privileged_approval::forget(&state.store, id).await {
        tracing::warn!(service = %id, error = %e, "forgetting the privileged approvals failed");
    }

    caller
        .audit("service.delete", &ns_ref(app.environment_id), Some(app.workspace_id), json!({ "service": app.name }))
        .await;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct Placement {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(default = "active")]
    pub role: String,
}
pub(crate) fn active() -> String {
    "active".into()
}

pub async fn place(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(placements): Json<Vec<Placement>>,
) -> ApiResult<Json<Vec<ServiceInstance>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, ns_ref(app.environment_id)).await?;
    let existing = state.store.list_instances(id).await?;
    let wanted: HashSet<ServerId> = placements.iter().map(|p| p.server_id).collect();
    let actor = caller.principal().to_string();

    // A drained node takes no new placements (D-177); checked before
    // anything changes.
    for p in placements.iter().filter(|p| !existing.iter().any(|i| i.server_id == p.server_id)) {
        let server = state.store.get_server(p.server_id).await.map_err(|_| ApiError::not_found("server not found"))?;

        if server.drained {
            return Err(ApiError::conflict("this node is drained: undrain it before placing services on it"));
        }
    }

    for i in &existing {
        if !wanted.contains(&i.server_id) {
            if i.status == "pending" {
                // A prepared (never deployed) placement: its automatic root goes.
                crate::app_roots::remove(&state.store, state.audit.as_ref(), &actor, &app, i.server_id).await?;
                state.store.delete_instance(id, i.server_id).await?;
            } else {
                return Err(ApiError::conflict("use Remove to take a deployed instance off its node"));
            }
        }
    }

    let mut new_nodes = Vec::new();

    for p in placements {
        if !matches!(p.role.as_str(), "active" | "standby") {
            return Err(ApiError::bad_request("role must be active or standby"));
        }

        caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, p.server_id)).await?;
        let server = state.store.get_server(p.server_id).await.map_err(|_| ApiError::not_found("server not found"))?;
        if !existing.iter().any(|i| i.server_id == p.server_id) && crate::app_roots::supported(&server) {
            new_nodes.push(p.server_id);
        }

        let mut inst = existing.iter().find(|i| i.server_id == p.server_id).cloned().unwrap_or(ServiceInstance {
            service_id: id,
            server_id: p.server_id,
            role: p.role.clone(),
            status: "pending".into(),
            state: None,
            last_job_id: None,
            last_error: None,
            updated_at: state.clock.now(),
            desired: forge_core::model::InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        });
        inst.role = p.role;
        state.store.put_instance(&inst).await?;
    }

    // F-03: a native app's account, folder and file root are provisioned as
    // soon as it is placed, so code can be uploaded before the first deploy.
    let mut prepare_jobs = Vec::new();

    if crate::app_roots::spec_for(&app).is_some() {
        for server in new_nodes {
            prepare_jobs.push(submit(&state, &caller, Submit::plain(&app, server, "prepare")).await?.id);
        }
    }

    caller
        .audit(
            "service.place",
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({ "service": app.name, "prepare_jobs": prepare_jobs }),
        )
        .await;

    Ok(Json(state.store.list_instances(id).await?))
}

/// Container volumes of `app` on `server` outside its own folder and the
/// node's approved file roots. When there are any, the caller needs
/// `stack.privileged` (administrators, MFA), the same rule as compose stacks;
/// the job re-authorizes it at every step and refuses mounts added later.
pub(crate) async fn privileged_mounts(
    state: &AppState,
    caller: &Caller,
    app: &Service,
    server: ServerId,
) -> ApiResult<Vec<String>> {
    let mounts = mounts_needing_approval(state, app, server).await?;
    authorize_privileged(caller, app, &mounts).await?;

    Ok(mounts)
}

/// The privileged settings of `app` on `server` (see [`privileged_mounts`]),
/// without authorizing them.
pub(crate) async fn mounts_needing_approval(
    state: &AppState,
    app: &Service,
    server: ServerId,
) -> ApiResult<Vec<String>> {
    let spec = build_spec(app, None).map_err(ApiError::bad_request)?;
    let roots = crate::stacks::bind_roots(&state.store, server).await;

    Ok(crate::jobs::app::privileged_mounts(&spec, &roots))
}

/// `stack.privileged` for `mounts` (none: nothing to check). A refusal names
/// the settings that made the deploy privileged (issue #83).
pub(crate) async fn authorize_privileged(caller: &Caller, app: &Service, mounts: &[String]) -> ApiResult<()> {
    if mounts.is_empty() {
        return Ok(());
    }

    caller.authorize(Action::StackPrivileged, ns_ref(app.environment_id)).await.map_err(|mut e| {
        e.message = format!(
            "{}; privileged settings of this service: {} (a host path outside its folder and the approved read-write directory roots, or an added capability, device or sysctl). A webhook or watched tag can deploy them only while the definition matches an MFA-approved deploy except for the image tag: deploy it once from a verified session",
            e.message,
            mounts.join(", ")
        );
        e
    })
}

/// Whose approval a deploy's privileged settings rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Approvals {
    /// The caller's own (`stack.privileged`, MFA).
    Caller,
    /// Also an earlier MFA-approved deploy of the same settings (webhooks,
    /// whose caller never has MFA; see `privileged_approval`).
    Earlier,
}

/// Submits one action on `app`'s instance on `server` as the caller.
pub(crate) async fn submit(state: &AppState, caller: &Caller, req: Submit<'_>) -> ApiResult<Job> {
    let job = crate::service_jobs::app_action_job(crate::service_jobs::AppActionRequest {
        app: req.app,
        server: req.server,
        action: req.action,
        tail: req.tail,
        cursor: req.cursor,
        privileged_mounts: req.privileged_mounts,
        principal: caller.principal(),
        context: caller.ctx(),
        idempotency_key: None,
        pinned_digest: None,
    });

    Ok(state.jobs.submit(job).await?)
}

/// What [`submit`] runs.
pub(crate) struct Submit<'a> {
    pub(crate) app: &'a Service,
    pub(crate) server: ServerId,
    pub(crate) action: &'a str,
    pub(crate) tail: u32,
    pub(crate) cursor: &'a str,
    pub(crate) privileged_mounts: &'a [String],
}

impl<'a> Submit<'a> {
    /// `action` on `server` with no log tail and no privileged mounts.
    pub(crate) const fn plain(app: &'a Service, server: ServerId, action: &'a str) -> Self {
        Self { app, server, action, tail: 0, cursor: "", privileged_mounts: &[] }
    }
}

pub async fn deploy(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    deploy_service(&state, &caller, id, Approvals::Caller).await
}

/// Deploys service `id` on its nodes as `caller`; `approvals` says whether
/// an earlier approval of its privileged settings may stand in.
pub(crate) async fn deploy_service(
    state: &AppState,
    caller: &Caller,
    id: ServiceId,
    approvals: Approvals,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    let (state, caller) = (state.clone(), caller.clone());
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    if crate::jobs::app::adopted_unit(&app).is_some() {
        return Err(ApiError::conflict(crate::jobs::app::ADOPTED_UNIT_NO_DEPLOY));
    }

    // In a Swarm cluster the swarm places the tasks: one job on a manager.
    if state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        let job = super::swarm::start_service_action(
            &state,
            &caller,
            &app,
            crate::jobs::swarm_service::ServiceAction::Deploy,
        )
        .await?;
        return Ok((StatusCode::ACCEPTED, Json(vec![job])));
    }

    let instances = state.store.list_instances(id).await?;
    if instances.is_empty() {
        return Err(ApiError::conflict(
            "the service is not placed on any node yet: choose its nodes first (`forge services place <service> --node <node>`, or Placement in the console)",
        ));
    }

    // Mounts outside the app folder and approved roots: checked for every node
    // before anything starts.
    let mut mounts = Vec::new();
    let mut earlier = Vec::new();

    for i in &instances {
        let m = mounts_needing_approval(&state, &app, i.server_id).await?;

        let reused = match approvals {
            Approvals::Earlier if !m.is_empty() => {
                crate::privileged_approval::covering(&state.store, &state.store, &app, i.server_id, &m).await?
            }
            _ => None,
        };

        if reused.is_none() {
            authorize_privileged(&caller, &app, &m).await?;
        }

        mounts.push(m);
        earlier.push(reused);
    }

    let nodes: Vec<ServerId> = instances.iter().map(|i| i.server_id).collect();
    let installs = install_runtimes(&state, &caller, &app, &nodes).await?;
    let runtime_installs = installs.len();
    let mut jobs = installs;
    let mut approved_by = Vec::new();

    for ((i, m), reused) in instances.iter().zip(&mounts).zip(&earlier) {
        let job = match reused {
            // The approving deploy's principal and context: the job engine
            // re-checks `stack.privileged` against them at every step.
            Some(a) => {
                approved_by.push(json!({ "job": a.job, "by": a.principal.to_string(), "server_id": i.server_id }));
                state
                    .jobs
                    .submit(crate::service_jobs::app_action_job(crate::service_jobs::AppActionRequest {
                        app: &app,
                        server: i.server_id,
                        action: "deploy",
                        tail: 0,
                        cursor: "",
                        privileged_mounts: m,
                        principal: a.principal.clone(),
                        context: a.context,
                        idempotency_key: None,
                        pinned_digest: None,
                    }))
                    .await?
            }
            None => {
                let job = submit(
                    &state,
                    &caller,
                    Submit { privileged_mounts: m, ..Submit::plain(&app, i.server_id, "deploy") },
                )
                .await?;

                // This approval may stand in for a later webhook deploy.
                if !m.is_empty() && caller.ctx().mfa {
                    crate::privileged_approval::record(
                        &state.store,
                        &app,
                        i.server_id,
                        job.id,
                        caller.principal(),
                        state.clock.now(),
                    )
                    .await?;
                }

                job
            }
        };

        jobs.push(job);
    }

    let privileged: Vec<&String> =
        mounts.iter().flatten().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    caller
        .audit(
            "service.deploy",
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({
                "service": app.name, "nodes": instances.len(), "privileged_mounts": privileged,
                "runtime_installs": runtime_installs, "approved_by_jobs": approved_by,
            }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(jobs)))
}

/// Starts installs of the runtimes `app` needs on `nodes` where they are
/// missing (`package.manage`, MFA-guarded): Docker Engine for a container,
/// the App Store runtimes it depends on. A deploy waits for them.
pub(crate) async fn install_runtimes(
    state: &AppState,
    caller: &Caller,
    app: &Service,
    nodes: &[ServerId],
) -> ApiResult<Vec<Job>> {
    let spec = build_spec(app, None).map_err(ApiError::bad_request)?;
    let mut installs = Vec::new();

    // A container needs Docker Engine: installed first on the nodes that
    // say they have none (see `container_runtime`).
    if spec.runtime == forge_catalog::Runtime::Container {
        let principal = caller.principal().to_string();
        let missing = crate::container_runtime::nodes_without_engine(state, &principal, nodes).await?;
        if !missing.is_empty() {
            let req = super::packages::InstallRequest {
                package: forge_catalog::apps::DOCKER_PACKAGE.to_owned(),
                version: crate::container_runtime::package_version()?.to_owned(),
                params: std::collections::BTreeMap::new(),
                server_ids: missing,
            };

            for s in super::packages::start_install(state, caller, req).await? {
                installs.push(s.job);
            }
        }
    }

    for d in &spec.dependencies {
        let mut missing = Vec::new();

        for server in nodes {
            let have = state.store.list_installations(Some(*server)).await?;
            let ok = have.iter().any(|x| {
                x.package == d.package
                    && x.version == d.version
                    && (x.status == "installed" || x.status.ends_with("ing"))
            });

            if !ok {
                missing.push(*server);
            }
        }

        if !missing.is_empty() {
            let req = super::packages::InstallRequest {
                package: d.package.clone(),
                version: d.version.clone(),
                params: d.params.clone(),
                server_ids: missing,
            };

            for s in super::packages::start_install(state, caller, req).await? {
                installs.push(s.job);
            }
        }
    }

    Ok(installs)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ActionInput {
    pub action: String,
    #[serde(default)]
    pub tail: u32,
    /// `follow`: the cursor returned by the previous segment.
    #[serde(default)]
    pub cursor: String,
}

pub async fn action(
    State(state): State<AppState>,
    caller: Caller,
    Path((id, server)): Path<(ServiceId, ServerId)>,
    Json(req): Json<ActionInput>,
) -> ApiResult<Json<Value>> {
    if !forge_catalog::apps::APP_ACTIONS.contains(&req.action.as_str()) {
        return Err(ApiError::bad_request("unknown action"));
    }

    let app = load_own(&state, id).await?;
    let needed =
        if matches!(req.action.as_str(), "status" | "logs" | "follow") { Action::View } else { Action::Deploy };

    if req.cursor.len() > 512 || req.cursor.contains(['\n', '\0']) {
        return Err(ApiError::bad_request("invalid cursor"));
    }

    caller.authorize(needed, svc_ref(app.id)).await?;

    if matches!(req.action.as_str(), "deploy" | "prepare") && crate::jobs::app::adopted_unit(&app).is_some() {
        return Err(ApiError::conflict(crate::jobs::app::ADOPTED_UNIT_NO_DEPLOY));
    }

    if !state.store.list_instances(id).await?.iter().any(|i| i.server_id == server) {
        return Err(ApiError::not_found("the service is not placed on this node"));
    }

    let mounts =
        if req.action == "deploy" { privileged_mounts(&state, &caller, &app, server).await? } else { Vec::new() };
    let job = submit(
        &state,
        &caller,
        Submit {
            app: &app,
            server,
            action: &req.action,
            tail: req.tail.clamp(0, 5000),
            cursor: &req.cursor,
            privileged_mounts: &mounts,
        },
    )
    .await?;

    if needed == Action::Deploy {
        caller
            .audit(
                &format!("service.{}", req.action),
                &ns_ref(app.environment_id),
                Some(app.workspace_id),
                json!({ "service": app.name, "server_id": server, "job_id": job.id, "privileged_mounts": mounts }),
            )
            .await;
    }

    // Quick actions answer inline; deploys and job runs are followed via Jobs.
    // `follow` segments stream through `GET /jobs/{id}/live`.
    let wait =
        if matches!(req.action.as_str(), "deploy" | "follow") { Duration::ZERO } else { Duration::from_secs(25) };
    let deadline = tokio::time::Instant::now() + wait;

    loop {
        let j = state.store.get_job(job.id).await?;
        match j.status {
            JobStatus::Succeeded => {
                return Ok(Json(json!({ "job_id": j.id, "status": "succeeded", "result": j.state.get("output") })));
            }
            JobStatus::Failed | JobStatus::Cancelled => {
                return Ok(Json(json!({ "job_id": j.id, "status": "failed", "error": j.last_error })));
            }
            _ if tokio::time::Instant::now() >= deadline => {
                return Ok(Json(json!({ "job_id": j.id, "status": "running" })));
            }
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

/// `POST /api/v1/services/adopt`: a running container (D-180) or an
/// existing systemd unit (D-186) as a service.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AdoptBody {
    #[schemars(with = "String")]
    pub environment_id: EnvironmentId,
    #[schemars(with = "String")]
    pub server_id: ServerId,
    /// The container's name or id on that node. Give this or `unit`.
    #[serde(default)]
    pub container: String,
    /// An existing systemd unit on that node (`postgresql.service`), adopted
    /// as a native service (D-186). Give this or `container`.
    #[serde(default)]
    pub unit: String,
    /// For `unit`: the TCP port it listens on (default health check).
    #[serde(default)]
    pub listen_port: Option<u16>,
    /// The service name; derived from the container or unit name when absent.
    #[serde(default)]
    pub name: Option<String>,
}

/// The adopted service and its instance.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct Adopted {
    #[schemars(with = "Value")]
    pub service: Service,
    #[schemars(with = "Value")]
    pub instance: ServiceInstance,
}

/// Reads the container through the node's agent (environment values too,
/// hence `container.inspect_env`) and records the service without
/// recreating the container. Needs `deploy` on the environment and
/// `server.manage` on the node.
pub async fn adopt(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<AdoptBody>,
) -> ApiResult<(StatusCode, Json<Adopted>)> {
    use crate::service_adopt::{AUDIT_ADOPT, AdoptError, AdoptRequest, AdoptUnitRequest};

    if body.container.is_empty() == body.unit.is_empty() {
        return Err(ApiError::bad_request("give either `container` or `unit`"));
    }

    let node = EntityRef::new(EntityKind::Server, body.server_id);
    let audit_body =
        json!({ "container": body.container, "unit": body.unit, "server_id": body.server_id, "name": body.name });

    // A container is read with its environment values; a unit only by state.
    let mut needs = vec![(Action::Deploy, ns_ref(body.environment_id)), (Action::ServerManage, node.clone())];

    if body.unit.is_empty() {
        needs.push((Action::ContainerInspectEnv, node.clone()));
    }

    for (action, resource) in needs {
        caller.authorize_with(action, resource, audit_body.clone()).await?;
    }

    let adopted = if body.unit.is_empty() {
        let req = AdoptRequest {
            environment_id: body.environment_id,
            server_id: body.server_id,
            container: body.container.clone(),
            name: body.name.clone(),
            principal: caller.principal(),
            console: None,
        };
        state.service_adopt.adopt(&req).await
    } else {
        let req = AdoptUnitRequest {
            environment_id: body.environment_id,
            server_id: body.server_id,
            unit: body.unit.clone(),
            name: body.name.clone(),
            listen_port: body.listen_port,
            principal: caller.principal(),
        };
        state.service_adopt.adopt_unit(&req).await
    };

    let (service, instance) = adopted.map_err(|e| match e {
        AdoptError::Invalid(m) => ApiError::bad_request(m),
        AdoptError::Conflict(m) => ApiError::conflict(m),
        AdoptError::AgentTooOld => {
            ApiError::new(StatusCode::CONFLICT, crate::service_adopt::AGENT_UPDATE_REQUIRED, e.to_string())
        }
        AdoptError::Domain(d) => d.into(),
    })?;
    caller
        .audit(
            AUDIT_ADOPT,
            &ns_ref(service.environment_id),
            Some(service.workspace_id),
            json!({
                "service": service.name, "runtime": service.runtime, "adopted_from": service.adopted_from,
                "server_id": instance.server_id,
            }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(Adopted { service, instance })))
}
