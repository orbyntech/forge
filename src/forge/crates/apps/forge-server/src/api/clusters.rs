//! Clusters: named groups of nodes inside a workspace, and node assignment.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::{Cluster, Server};
use forge_core::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{NodesArea, NodesState};
use crate::auth::Caller;
use crate::auth::Ws;
use crate::error::{ApiError, ApiResult};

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
    let mut out = Vec::new();

    for c in state.clusters.list_clusters(ws).await? {
        if !caller.can(Action::View, EntityRef::cluster(c.id)).await {
            continue;
        }

        let members: Vec<&Server> = servers.iter().filter(|s| s.cluster_id == Some(c.id)).collect();
        let online = members.iter().filter(|s| s.status == forge_core::model::AgentStatus::Online).count();
        let mut v = serde_json::to_value(&c).map_err(forge_core::DomainError::internal)?;
        v["node_count"] = json!(members.len());
        v["nodes_online"] = json!(online);
        out.push(v);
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
        if state.clusters.get_cluster(c).await?.workspace_id != server.workspace_id {
            return Err(ApiError::bad_request("cluster belongs to another workspace"));
        }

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
    if let Some(old) = leaving {
        handover_blockers(&state, id, old).await?;
    }

    state.clusters.assign_server(id, req.cluster_id, req.environment_id).await?;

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
                let cmd = crate::jobs::agent_command::NodeCommand::Fabric {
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
        super::fabric_reconcile::membership_changed(&state, &affected).await;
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

/// Whether `node` is listed in the profile's ingress edges. An empty edge
/// list (after **Remove profile**) means no edge (#25).
fn is_edge(profile: &Value, node: ServerId) -> bool {
    let id = node.to_string();
    profile["ingress"]["edges"]
        .as_array()
        .is_some_and(|edges| edges.iter().any(|e| e["server_id"].as_str() == Some(id.as_str())))
}

/// Roles a node has in its cluster that must move before the node does.
async fn handover_blockers(state: &NodesArea, node: ServerId, cluster: ClusterId) -> ApiResult<()> {
    let mut roles = Vec::new();

    if let Some(m) = state.swarm_members.get_member(node).await?
        && m.cluster_id == cluster
    {
        // Failed members too: the node may still be in the swarm until a
        // forced leave has removed it.
        roles.push("Docker Swarm member (Cluster → Swarm → Leave)");
    }

    if let Some(p) = state.cluster_profiles.get_cluster_profile(cluster).await?
        && is_edge(&p.profile, node)
    {
        roles.push("ingress edge (Cluster → Ingress)");
    }

    if roles.is_empty() {
        return Ok(());
    }

    Err(ApiError::conflict(format!(
        "the node is still the cluster's {}; move that role to another node first",
        roles.join(" and ")
    )))
}
