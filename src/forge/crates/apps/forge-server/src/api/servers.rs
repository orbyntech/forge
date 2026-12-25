//! Servers, enrollment tokens, revocation and agent commands.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_api_types::node::RevokeRequest;
use forge_core::model::{AgentStatus, Job, Server};
use forge_core::*;
use forge_nodes::enrolment::TokenRequest;
use forge_nodes::revocation::{Confirmation, Renamed, Revocation};
use serde::Deserialize;
use serde_json::{Value, json};

use super::views::ServerView;
use crate::api::areas::{NodesArea, NodesState};
use crate::auth::Caller;
use crate::auth::Ws;
use crate::error::ApiResult;
use crate::events::ServerEvent;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ServerQuery {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
}

/// Nodes you can see, each with `facts` (OS, kernel, CPUs, RAM, disk) and
/// `tags`. `?tag=dc:fra1` (repeatable, or comma-separated) keeps nodes carrying every tag.
pub async fn list(
    State(state): State<NodesState>,
    caller: Caller,
    Query(q): Query<ServerQuery>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> ApiResult<Json<Vec<ServerView>>> {
    use forge_core::tags::{TagKind, has_all};
    let wanted: Vec<String> = url::form_urlencoded::parse(raw.unwrap_or_default().as_bytes())
        .filter(|(k, _)| k == "tag")
        // `?tag=a,b` and `?tag=a&tag=b` mean the same (tags never contain commas).
        .flat_map(|(_, v)| v.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect::<Vec<_>>())
        .collect();
    let all = state.servers.list_servers(q.workspace).await?;
    let allowed = caller.can_many(Action::View, all.iter().map(|s| EntityRef::server(s.id)).collect()).await;
    let facts = state.facts.all_facts().await?;
    let tags = state.tags.tags_of_kind(TagKind::Server).await?;
    let mut out = Vec::new();

    for (s, ok) in all.into_iter().zip(allowed) {
        let t = tags.get(&s.id.to_string()).cloned().unwrap_or_default();
        if !ok || !has_all(&t, &wanted) {
            continue;
        }

        let facts = forge_nodes::facts::with_live(&state.telemetry, s.id, facts.get(&s.id));
        let reported_hostname = forge_nodes::hostname::reported(&s, &facts);
        out.push(ServerView { server: s, reported_hostname, facts, tags: t, dns: None });
    }

    Ok(Json(out))
}

/// One node, with `facts` and `tags`.
pub async fn get(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<ServerView>> {
    use forge_core::tags::TagKind;
    caller.authorize(Action::View, EntityRef::server(id)).await?;
    let s = state.servers.get_server(id).await?;
    let facts = state.facts.all_facts().await?;
    let facts = forge_nodes::facts::with_live(&state.telemetry, id, facts.get(&id));
    let tags = state.tags.tags_of(TagKind::Server, &id.to_string()).await?;
    let dns = Some(super::names::of_node(&state, &s).await);

    let reported_hostname = forge_nodes::hostname::reported(&s, &facts);

    Ok(Json(ServerView { server: s, reported_hostname, facts, tags, dns }))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateToken {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    /// Validity in minutes (1–1440, default 60).
    #[serde(default)]
    pub ttl_minutes: Option<u32>,
    /// Cluster the node joins when it enrolls with this token.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<forge_core::ClusterId>,
    /// Expected host name, shown in the onboarding list until it enrolls.
    #[serde(default)]
    pub hostname: Option<String>,
}

pub async fn create_enrollment_token(
    State(state): State<NodesState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    Ws(org): Ws,
    Json(req): Json<CreateToken>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let scope = state.enrolment.token_scope(org, req.environment_id).await?;
    caller.authorize(Action::ServerEnroll, scope.clone()).await?;

    if let Some(c) = req.cluster_id {
        state.enrolment.check_cluster(org, c).await?;
        caller.authorize(Action::ServerEnroll, EntityRef::new(EntityKind::Cluster, c)).await?;
    }

    let issued = state
        .enrolment
        .create_token(&TokenRequest {
            workspace: org,
            environment_id: req.environment_id,
            ttl_minutes: req.ttl_minutes,
            cluster_id: req.cluster_id,
            hostname: req.hostname,
            created_by: caller.principal(),
        })
        .await?;
    let (token, ttl) = (&issued.token, issued.ttl_minutes);
    caller
        .audit(
            forge_core::audit_actions::SERVER_ENROLLMENT_TOKEN_CREATE,
            &scope,
            Some(org),
            json!({ "token_id": token.id, "ttl_minutes": ttl, "cluster_id": req.cluster_id }),
        )
        .await;

    // From the address this person is on (D-167).
    let urls = crate::request_origin::NodeUrls::from_state(&state, &origin);
    let (server, forge_url) = (&urls.agent_url, &urls.forge_url);

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": token.id,
            "token": issued.display,
            "expires_at": token.expires_at,
            // The commands prompt for the token, so it never lands in argv,
            // shell history or the screen.
            "install": {
                "linux": format!("{LINUX_TOKEN_PROMPT}forge-agent enroll --server {server}; unset FORGE_ENROLL_TOKEN"),
                // install.ps1 downloads and verifies the agent, enrolls with the
                // token from the environment and installs the ForgeAgent service
                // (D-079); it removes the variable when it is done.
                "windows": format!("{WINDOWS_TOKEN_PROMPT}irm {forge_url}/install.ps1 | iex"),
            }
        })),
    ))
}

/// POSIX shell: reads the enrollment token without echo into the environment.
const LINUX_TOKEN_PROMPT: &str =
    "printf 'Enrollment token: '; stty -echo; read -r FORGE_ENROLL_TOKEN; stty echo; echo; export FORGE_ENROLL_TOKEN; ";
/// PowerShell 5.1 and 7: reads the token masked into the environment.
const WINDOWS_TOKEN_PROMPT: &str = "$t = Read-Host 'Enrollment token' -AsSecureString; $env:FORGE_ENROLL_TOKEN = [Net.NetworkCredential]::new('', $t).Password; Remove-Variable t; ";

pub async fn revoke(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    body: Option<Json<forge_api_types::node::RevokeRequest>>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;
    let server = state.servers.get_server(id).await?;
    confirm(&state, &caller, &server, forge_core::audit_actions::SERVER_REVOKE, body.map(|b| b.0).unwrap_or_default())
        .await?;
    state.revocation.revoke(&server).await?;

    state.publish(ServerEvent::server(id, AgentStatus::Revoked));

    // The analytics worker stops taking its uploads now (D-145).
    state.analytics_maps.nudge();

    // The other members drop the revoked node from their peers now (#24).
    if let Some(c) = server.cluster_id {
        state.fabric_reconciler.membership_changed(&[c]).await;
    }

    caller
        .audit(
            forge_core::audit_actions::SERVER_REVOKE,
            &EntityRef::server(id),
            Some(server.workspace_id),
            json!({ "cert_serial": server.cert_serial }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /servers/{id}`: removes a node for good. Its certificate is
/// revoked, then the node and everything recorded for it are deleted (see
/// `ServerRepository::delete_server`), so the machine can enroll again
/// under the same name as a fresh node. Confirmed like a revoke.
pub async fn remove(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    body: Option<Json<forge_api_types::node::RevokeRequest>>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;
    let server = state.servers.get_server(id).await?;
    Revocation::check_removable(&server)?;
    confirm(&state, &caller, &server, forge_core::audit_actions::SERVER_REMOVE, body.map(|b| b.0).unwrap_or_default())
        .await?;
    state.revocation.remove(&server).await?;
    state.publish(ServerEvent::server(id, AgentStatus::Revoked));
    state.analytics_maps.nudge();

    if let Some(c) = server.cluster_id {
        if let Err(e) = super::fabric::reallocate(&state, c).await {
            tracing::warn!(error = ?e, cluster = %c, "could not replan the fabric after removing a node");
        }

        state.fabric_reconciler.membership_changed(&[c]).await;
    }

    state.names.poke();
    caller
        .audit(
            forge_core::audit_actions::SERVER_REMOVE,
            &EntityRef::server(id),
            Some(server.workspace_id),
            json!({
                "hostname": server.hostname,
                "display_name": server.display_name,
                "cluster_id": server.cluster_id,
                "cert_serial": server.cert_serial,
            }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

/// Checks a revoke or remove confirmation (see
/// [`Revocation::confirm`]). Refusals are audited as `action`.
async fn confirm(
    state: &NodesArea,
    caller: &Caller,
    server: &forge_core::model::Server,
    action: &str,
    req: RevokeRequest,
) -> ApiResult<()> {
    let confirmation = Confirmation {
        user: &caller.session.user,
        session_mfa: caller.ctx().mfa,
        confirm_hostname: &req.confirm_hostname,
        totp_code: req.totp_code.as_deref(),
    };

    if let Err(refused) = state.revocation.confirm(server, confirmation).await {
        if let Some(reason) = refused.audit {
            caller.audit_denied(action, &EntityRef::server(server.id), Some(server.workspace_id), reason).await;
        }

        return Err(refused.error.into());
    }

    Ok(())
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CommandRequest {
    /// `{"type": "ping"}`, `{"type": "collect_facts"}`, `{"type": "service_status", "name": "nginx"}`
    pub command: Value,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

pub async fn command(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<CommandRequest>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let job = state
        .commands
        .submit(forge_nodes::commands::CommandRequest {
            server: id,
            command: req.command,
            idempotency_key: req.idempotency_key,
            principal: caller.principal(),
            context: caller.ctx(),
        })
        .await?;

    // A repeated idempotency key returns the first job, state included.
    Ok((StatusCode::ACCEPTED, Json(super::jobs::redact_job(job))))
}

/// `PUT /api/v1/servers/{id}/name`: renames a node in the console. The
/// machine's hostname is untouched.
pub async fn rename(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<forge_api_types::node::RenameRequest>,
) -> ApiResult<Json<Server>> {
    caller.authorize(Action::ServerRename, EntityRef::server(id)).await?;
    let Renamed { before: server, to: new } = state.revocation.rename(id, &req.name).await?;
    caller
        .audit(
            forge_core::audit_actions::SERVER_RENAME,
            &EntityRef::server(id),
            Some(server.workspace_id),
            json!({ "from": server.display_name, "to": new, "hostname": server.hostname }),
        )
        .await;

    // A node that has no local name yet takes one from this name (D-084).
    state.names.poke();

    Ok(Json(state.servers.get_server(id).await?))
}

/// `PUT /api/v1/servers/{id}/hostname`: makes the hostname the node reports
/// the one Forge uses (D-293). The console name and DNS label stay.
pub async fn accept_hostname(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<forge_api_types::node::AcceptHostnameRequest>,
) -> ApiResult<Json<Server>> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;
    let change = state.hostnames.accept(id, &req.hostname).await?;
    let server = state.servers.get_server(id).await?;
    caller
        .audit(
            forge_core::audit_actions::SERVER_HOSTNAME_ACCEPT,
            &EntityRef::server(id),
            Some(server.workspace_id),
            serde_json::to_value(change).map_err(DomainError::internal)?,
        )
        .await;

    Ok(Json(server))
}

/// Audit name of draining a node.
pub const AUDIT_DRAIN: &str = "server.drain";
/// Audit name of undraining a node.
pub const AUDIT_UNDRAIN: &str = "server.undrain";

/// `POST /api/v1/servers/{id}/drain` (`node.drain`): placement skips the
/// node and the service reconciler moves its movable services elsewhere.
pub async fn drain(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<Server>> {
    set_drained(&state, &caller, id, true).await
}

/// `POST /api/v1/servers/{id}/undrain` (`node.drain`): the node takes new
/// placements again.
pub async fn undrain(
    State(state): State<NodesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<Server>> {
    set_drained(&state, &caller, id, false).await
}

async fn set_drained(state: &NodesArea, caller: &Caller, id: ServerId, drained: bool) -> ApiResult<Json<Server>> {
    caller.authorize(Action::NodeDrain, EntityRef::server(id)).await?;
    let server = state.reconciler.set_drained(id, drained).await?;
    let action = if drained { AUDIT_DRAIN } else { AUDIT_UNDRAIN };
    caller
        .audit(action, &EntityRef::server(id), Some(server.workspace_id), json!({ "hostname": server.hostname }))
        .await;

    Ok(Json(server))
}
