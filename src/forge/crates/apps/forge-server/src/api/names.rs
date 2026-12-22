//! Local names (D-084): the fleet's names with their addresses and ports,
//! and a node's DNS label.

use std::collections::{BTreeSet, HashMap};

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::views::WorkspaceName;
use crate::api::areas::{NodesArea, NodesState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NamesQuery {
    /// Only this workspace's names.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Only the `stack-service` and `replica` names of this compose stack
    /// (`forge stacks apply` prints them); `view` on its environment.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub stack: Option<StackId>,
}

/// The `app` value of a stack's name rows (`<environment label>/<stack>`)
/// when `stack` is asked for. Authorizes `view` on its environment.
async fn stack_filter(state: &NodesArea, caller: &Caller, stack: Option<StackId>) -> ApiResult<Option<String>> {
    let Some(id) = stack else { return Ok(None) };
    let (environment, app) = forge_nodes::names::stack_app(&*state.stacks, &*state.tenancy, id)
        .await?
        .ok_or_else(|| ApiError::not_found("stack not found"))?;
    caller.authorize(Action::View, EntityRef::new(EntityKind::Environment, environment)).await?;

    Ok(Some(app))
}

/// Whether a row belongs to the asked stack (every row without a filter).
fn in_stack(r: &forge_nodes::names::NameRow, app: Option<&str>) -> bool {
    let stack_kind = r.kind == forge_nodes::names::KIND_STACK_SERVICE || r.kind == forge_nodes::names::KIND_REPLICA;

    app.is_none_or(|a| stack_kind && r.app.as_deref() == Some(a))
}

/// `GET /api/v1/names`: every name the caller may see (nodes and services
/// on nodes they can view), with addresses, published ports and each
/// node's sync state.
pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Query(q): Query<NamesQuery>,
) -> ApiResult<Json<Value>> {
    let app = stack_filter(&state, &caller, q.stack).await?;
    let servers = state.servers.list_servers(q.workspace).await?;
    let allowed = caller.can_many(Action::View, servers.iter().map(|s| EntityRef::server(s.id)).collect()).await;
    let visible: HashMap<ServerId, WorkspaceId> =
        servers.iter().zip(allowed).filter(|(_, ok)| *ok).map(|(s, _)| (s.id, s.workspace_id)).collect();
    let workspaces: BTreeSet<String> = visible.values().map(ToString::to_string).collect();
    let mut names = Vec::new();
    let mut nodes = Vec::new();

    for ws in workspaces.iter().filter_map(|w| w.parse::<WorkspaceId>().ok()) {
        let fleet = state.names.fleet(ws).await.map_err(|e| ApiError::from(DomainError::internal(e)))?;

        for r in fleet.rows.iter().filter(|r| visible.contains_key(&r.server_id) && in_stack(r, app.as_deref())) {
            names.push(WorkspaceName { row: r.clone(), workspace_id: ws });
        }

        for s in fleet.servers.iter().filter(|s| visible.contains_key(&s.id)) {
            let l = fleet.labels.get(&s.id);
            nodes.push(json!({
                "server_id": s.id,
                "label": l.map(|l| l.label.clone()),
                "label_set": l.is_some_and(|l| l.explicit),
                "name": forge_nodes::names::node_name(&fleet, s.id).map(|r| r.name.clone()),
                "sync": state.names.node_sync(s.id),
            }));
        }
    }

    let (suffix, suffix_source) = state.names.suffix().with_source().await?;

    Ok(Json(json!({
        "enabled": state.config.names.enabled,
        "suffix": suffix,
        "suffix_source": suffix_source,
        "names": names,
        "nodes": nodes,
    })))
}

/// `PUT /api/v1/servers/{id}/dns-name`: sets a node's DNS label (unique in
/// its workspace). Every node's hosts file follows within one pass.
pub async fn set_dns_name(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<forge_api_types::name::DnsNameRequest>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::ServerRename, EntityRef::server(id)).await?;
    let server = state.servers.get_server(id).await?;
    let change = state.names.set_label(&server, &req.label).await?;
    caller
        .audit(
            forge_core::audit_actions::SERVER_DNS_RENAME,
            &EntityRef::server(id),
            Some(server.workspace_id),
            json!({
                "from": change.old.as_ref().map(|l| &l.label),
                "to": change.label,
                "set": change.explicit,
                "name": change.name,
            }),
        )
        .await;
    state.names.poke();

    Ok(Json(json!({
        "server_id": id,
        "label": change.label,
        "label_set": change.explicit,
        "name": change.name,
    })))
}

/// DNS details for one node (`GET /servers/{id}`).
pub async fn of_node(state: &NodesArea, server: &forge_core::model::Server) -> Value {
    let Ok(fleet) = state.names.fleet(server.workspace_id).await else { return Value::Null };
    let l = fleet.labels.get(&server.id);

    json!({
        "label": l.map(|l| l.label.clone()),
        "label_set": l.is_some_and(|l| l.explicit),
        "name": forge_nodes::names::node_name(&fleet, server.id).map(|r| r.name.clone()),
        "sync": state.names.node_sync(server.id),
    })
}

/// The suffix answer: the one in use, where it comes from, and the config
/// file's value (what clearing the setting goes back to).
async fn suffix_view(state: &NodesArea) -> ApiResult<Value> {
    let (suffix, source) = state.names.suffix().with_source().await?;

    Ok(json!({
        "suffix": suffix,
        "source": source,
        "config_suffix": state.config.names.suffix,
        "default_suffix": forge_catalog::names::DEFAULT_SUFFIX,
    }))
}

/// `GET /api/v1/names/suffix`: the suffix every local name ends in and
/// where it comes from (`setting`, `config` or `default`). `view` on the
/// workspace.
pub async fn get_suffix(
    State(state): State<NodesState>,
    caller: Caller,
    crate::auth::Ws(ws): crate::auth::Ws,
) -> ApiResult<Json<Value>> {
    // Any role in the workspace: every local name a member sees ends in it.
    if !forge_identity::console_access::is_member(&*state.bindings, &*state.resolver, caller.session.user.id, ws)
        .await?
    {
        caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    }

    Ok(Json(suffix_view(&state).await?))
}

/// `PUT /api/v1/names/suffix`: sets the suffix of every local name in the
/// fleet. `system.update` on the platform (it changes every node) and an
/// MFA-verified session. Every node's hosts block is replaced on the next
/// pass; the old names stop resolving.
pub async fn put_suffix(
    State(state): State<NodesState>,
    caller: Caller,
    Json(req): Json<forge_api_types::name::SuffixRequest>,
) -> ApiResult<Json<Value>> {
    let platform = EntityRef::platform();

    if state.sign_in.mfa_policy.required() && !caller.ctx().mfa {
        caller.audit_denied(forge_core::audit_actions::NAMES_SUFFIX_UPDATE, &platform, None, "MFA required").await;
        return Err(ApiError::step_up_required("changing the local name suffix needs an MFA-verified session"));
    }

    caller.authorize(Action::SystemUpdate, platform.clone()).await?;
    let new = req.suffix.trim().to_owned();
    if !new.is_empty()
        && let Err(e) = forge_catalog::names::check_suffix(&new)
    {
        caller.audit_denied(forge_core::audit_actions::NAMES_SUFFIX_UPDATE, &platform, None, &e).await;
        return Err(ApiError::bad_request(e));
    }

    let (old, old_source) = state.names.suffix().with_source().await?;

    state.names.set_suffix(&new).await?;

    let view = suffix_view(&state).await?;
    caller
        .audit(
            forge_core::audit_actions::NAMES_SUFFIX_UPDATE,
            &platform,
            None,
            json!({ "from": old, "from_source": old_source, "to": view["suffix"], "source": view["source"] }),
        )
        .await;
    state.names.poke();

    Ok(Json(view))
}
