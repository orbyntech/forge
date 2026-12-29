//! Authorization refs, the service view, listing and loading.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::deploy::SlotRecord;
use forge_core::model::{Service, ServiceInstance};
use forge_core::ports::ServiceRepository;
use forge_core::{Action, EntityKind, EntityRef, EnvironmentId, ServiceId};
use forge_nodes::environments::PlaceNames;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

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
    /// The names of its environment and project, also for a caller who may
    /// view neither: a grant on a service alone must still tell two services
    /// of the same name apart.
    #[serde(flatten)]
    pub place: PlaceNames,
    pub instances: Vec<ServiceInstance>,
    /// The copies a release rollout put on each node, two per node while the
    /// new release starts next to the old one. Empty for a service that was
    /// only deployed in place.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<SlotRecord>,
    /// The caller may deploy, start, stop and restart it (`deploy` on its
    /// environment). A hint for the console; every action is still authorized.
    pub can_deploy: bool,
    /// Whether deploys follow the release strategy. Only `GET /services/{id}`
    /// fills it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deploy_strategy: Option<crate::deploy::strategy::StrategyView>,
    /// Whether unhealthy copies leave the endpoints, and which are out now.
    /// Only `GET /services/{id}` fills it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traffic: Option<super::traffic::TrafficView>,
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
    State(state): State<WorkloadsState>,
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

    let visible: Vec<Service> =
        apps.into_iter().filter(|a| allowed.contains(&a.environment_id) || app_allowed.contains(&a.id)).collect();
    let ids: Vec<ServiceId> = visible.iter().map(|a| a.id).collect();
    let mut slots_by_app = state.deploy.copies_of(&ids).await?;
    let places = state.environments.place_names(&visible).await?;

    Ok(Json(
        visible
            .into_iter()
            .map(|app| {
                let instances = by_app.remove(&app.id).unwrap_or_default();
                let slots = slots_by_app.remove(&app.id).into_iter().flatten().collect();
                let can_deploy = deployable.contains(&app.environment_id) || app_deployable.contains(&app.id);
                AppView {
                    place: places.of(app.environment_id),
                    app,
                    instances,
                    slots,
                    can_deploy,
                    deploy_strategy: None,
                    traffic: None,
                    console_urls: Vec::new(),
                    shell_targets: Vec::new(),
                }
            })
            .collect(),
    ))
}

pub(crate) async fn load(state: &crate::platform::Platform, id: ServiceId) -> ApiResult<Service> {
    state.store.get_service(id).await?.ok_or_else(|| ApiError::not_found("service not found"))
}

/// Like [`load`], for changes: services that belong to a compose stack are
/// managed through the stack, never directly.
pub(crate) async fn load_own(state: &crate::platform::Platform, id: ServiceId) -> ApiResult<Service> {
    own(load(state, id).await?)
}

/// [`load_own`] on the services port, for areas that hold no store.
pub(crate) async fn load_own_from(services: &dyn ServiceRepository, id: ServiceId) -> ApiResult<Service> {
    own(services.get_service(id).await?.ok_or_else(|| ApiError::not_found("service not found"))?)
}

/// Refuses a service that belongs to a compose stack.
fn own(app: Service) -> ApiResult<Service> {
    if app.runtime == forge_core::model::ServiceRuntime::ComposeService {
        let stack = app.spec.get("stack").and_then(Value::as_str).unwrap_or_default();
        return Err(ApiError::conflict(format!(
            "`{}` belongs to the compose stack `{stack}`; change it from the stack",
            app.name
        )));
    }

    Ok(app)
}

pub async fn get(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<AppView>> {
    let app = load(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;
    let place = state.environments.place_names([&app]).await?.of(app.environment_id);
    let instances = state.store.list_instances(id).await?;
    let can_deploy = caller.can(Action::Deploy, svc_ref(app.id)).await;
    let slots = state.deploy.copies(id).await?;
    let deploy_strategy = Some(state.deploy.strategy_view(&app).await?);
    let traffic = Some(super::traffic::view(&state, id).await?);
    let console_urls = crate::service_console::console_urls(&state, &app, &instances).await?;
    let shell_targets = crate::service_console::shell_targets(&state, &caller, &app, &instances).await?;

    Ok(Json(AppView {
        app,
        place,
        instances,
        slots,
        can_deploy,
        deploy_strategy,
        traffic,
        console_urls,
        shell_targets,
    }))
}
