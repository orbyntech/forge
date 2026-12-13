//! Clusters: named groups of nodes inside a workspace, and node assignment.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::{Cluster, Server};
use forge_core::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::NodesState;
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::auth::Ws;
use crate::error::ApiResult;

/// A row of `GET /clusters`: the cluster with its node and usage counts.
#[derive(Serialize)]
struct ClusterRow<'a> {
    #[serde(flatten)]
    cluster: &'a Cluster,
    node_count: usize,
    nodes_online: usize,
    environment_count: usize,
    service_count: usize,
}

/// Audit details of a region change.
#[derive(Serialize)]
struct RegionDetails<'a> {
    name: &'a str,
    region: Option<&'a str>,
}

pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<Vec<serde_json::Value>>> {
    // Any role in the workspace may list; each cluster is then filtered by
    // `Action::View` on it, so a person with a role on one cluster sees that
    // cluster. Without any role here the request is refused (and recorded).
    if !forge_identity::console_access::is_member(&*state.bindings, &*state.resolver, caller.session.user.id, ws)
        .await?
    {
        caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    }

    let servers = state.servers.list_servers(Some(ws)).await?;
    let usage = state.cluster_service.usage(ws).await?;
    let mut out = Vec::new();

    for c in state.clusters.list_clusters(ws).await? {
        if !caller.can(Action::View, EntityRef::cluster(c.id)).await {
            continue;
        }

        let members: Vec<&Server> = servers.iter().filter(|s| s.cluster_id == Some(c.id)).collect();
        let online = members.iter().filter(|s| s.status == forge_core::model::AgentStatus::Online).count();

        // A cluster missing from the counts holds nothing yet.
        let u = usage.get(&c.id);
        let row = ClusterRow {
            cluster: &c,
            node_count: members.len(),
            nodes_online: online,
            environment_count: u.map_or(0, |u| u.environments),
            service_count: u.map_or(0, |u| u.services),
        };
        out.push(serde_json::to_value(&row).map_err(forge_core::DomainError::internal)?);
    }

    Ok(Json(out))
}

pub async fn create(
    State(state): State<NodesState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_nodes::clusters::ClusterInput>,
) -> ApiResult<(StatusCode, Json<Cluster>)> {
    caller.authorize(Action::WorkspaceManage, EntityRef::new(EntityKind::Workspace, ws)).await?;
    let c = state.cluster_service.create(ws, &req).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_CREATE,
            &EntityRef::cluster(c.id),
            Some(ws),
            json!({ "name": c.name, "mode": c.mode.as_str() }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(c)))
}

pub async fn get(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<Json<Cluster>> {
    caller.authorize(Action::View, EntityRef::cluster(id)).await?;
    Ok(Json(state.clusters.get_cluster(id).await?))
}

pub async fn update(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<forge_nodes::clusters::ClusterInput>,
) -> ApiResult<Json<Cluster>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::cluster(id)).await?;
    let c = state.cluster_service.update(id, &req).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_UPDATE,
            &EntityRef::cluster(id),
            Some(c.workspace_id),
            json!({ "name": c.name }),
        )
        .await;

    Ok(Json(c))
}

/// `PATCH /clusters/{id}`: changes the fields given (the region).
pub async fn patch(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
    Json(req): Json<forge_api_types::cluster::UpdateCluster>,
) -> ApiResult<Json<Cluster>> {
    caller.authorize(Action::WorkspaceManage, EntityRef::cluster(id)).await?;

    let Some(region) = req.region else { return Ok(Json(state.clusters.get_cluster(id).await?)) };

    let c = state.cluster_service.set_region(id, region.as_deref()).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_UPDATE,
            &EntityRef::cluster(id),
            Some(c.workspace_id),
            audit_value(&RegionDetails { name: &c.name, region: c.region.as_deref() }),
        )
        .await;

    Ok(Json(c))
}

pub async fn delete(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ClusterId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::WorkspaceManage, EntityRef::cluster(id)).await?;
    let c = state.cluster_service.delete(id).await?;
    caller
        .audit(
            forge_core::audit_actions::CLUSTER_DELETE,
            &EntityRef::cluster(id),
            Some(c.workspace_id),
            json!({ "name": c.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AssignNode {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<ClusterId>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    /// With a Swarm `cluster_id`: join the node to the cluster's swarm in this
    /// role right away (`swarm.manage`, MFA). Absent: assign only.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub swarm_role: Option<forge_core::swarm::MemberRole>,
}

/// `PATCH /servers/{id}`: move a node into a cluster and/or environment.
pub async fn assign(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<AssignNode>,
) -> ApiResult<Json<Server>> {
    caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, id)).await?;
    let server = state.servers.get_server(id).await?;

    if let Some(c) = req.cluster_id {
        state.cluster_service.check_cluster(server.workspace_id, c).await?;

        // Moving a node into a cluster requires management rights on the cluster too.
        caller.authorize(Action::ServerEnroll, EntityRef::cluster(c)).await?;
    }

    state.cluster_service.check_environment(server.workspace_id, req.environment_id).await?;

    // Enrolling into an environment, and taking a node out of a cluster or
    // environment, need `server.enroll` there (as an enrollment token does).
    if req.environment_id != server.environment_id {
        if let Some(n) = req.environment_id {
            caller.authorize(Action::ServerEnroll, EntityRef::new(EntityKind::Environment, n)).await?;
        }

        if let Some(n) = server.environment_id {
            caller.authorize(Action::ServerEnroll, EntityRef::new(EntityKind::Environment, n)).await?;
        }
    }

    if let Some(old) = server.cluster_id.filter(|old| Some(*old) != req.cluster_id) {
        caller.authorize(Action::ServerEnroll, EntityRef::cluster(old)).await?;
    }

    let leaving = server.cluster_id.filter(|old| Some(*old) != req.cluster_id);
    state.cluster_service.assign(&server, req.cluster_id, req.environment_id).await?;

    // Keep the fabric address plans in step with membership.
    if let Some(c) = req.cluster_id
        && let Err(e) = super::fabric::reallocate(&state, c).await
    {
        state.clusters.assign_server(id, server.cluster_id, server.environment_id).await?;
        return Err(e);
    }

    if let Some(old) = leaving {
        super::fabric::reallocate(&state, old).await?;

        // Handover: the node leaves the old cluster's network (its WireGuard
        // interface) in the background; the new cluster's reconciler adds it
        // to the new network.
        let (s, principal, ctx) = (state.clone(), caller.principal(), caller.ctx());
        let iface = forge_catalog::fabric::interface_name(&old.to_string());

        if state.fabrics.get_fabric(old).await?.is_some() {
            tokio::spawn(async move {
                let cmd = forge_nodes::jobs::agent_command::NodeCommand::Fabric {
                    op: forge_catalog::fabric::FabricOp::Remove { iface: iface.to_owned() },
                };

                if let Err(e) =
                    super::sites::run_as(&s, principal, ctx, id, cmd, std::time::Duration::from_secs(120)).await
                {
                    tracing::warn!(error = %e.message, %id, "handover: removing the old cluster network failed");
                }
            });
        }
    }

    // Every member of the old and the new fabric re-plans now (#24).
    if req.cluster_id != server.cluster_id {
        let affected: Vec<ClusterId> = leaving.into_iter().chain(req.cluster_id).collect();
        state.fabric_reconciler.membership_changed(&affected).await;
    }

    caller
        .audit(
            forge_core::audit_actions::SERVER_ASSIGN,
            &EntityRef::new(EntityKind::Server, id),
            Some(server.workspace_id),
            json!({ "cluster_id": req.cluster_id, "environment_id": req.environment_id }),
        )
        .await;

    if let (Some(c), Some(role)) = (req.cluster_id, req.swarm_role) {
        let join = super::swarm::JoinInput {
            server_id: id,
            role,
            advertise_addr: None,
            default_addr_pool: Vec::new(),
            autolock: false,
        };
        super::swarm::start_join(&state, &caller, c, join).await?;
    }

    Ok(Json(state.servers.get_server(id).await?))
}
