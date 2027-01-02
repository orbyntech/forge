//! Adopting a running container as a service.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_core::model::{Service, ServiceInstance};
use forge_core::{Action, EntityKind, EntityRef, EnvironmentId, ServerId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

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
    State(state): State<WorkloadsState>,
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

    // No deploy follows for a unit: its checks start with this (D-298).
    if !body.unit.is_empty() {
        state.health.ingest.push(&service, instance.server_id, true);
    }

    Ok((StatusCode::CREATED, Json(Adopted { service, instance })))
}
