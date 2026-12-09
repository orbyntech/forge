//! `GET /agents/versions`.

use axum::Json;
use axum::extract::State;
use forge_core::model::AgentStatus;
use forge_core::{Action, EntityRef, ServerId};
use serde::Serialize;

use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::ApiResult;
use forge_nodes::agent_update_policy::{is_ahead, is_outdated};

/// One node in `GET /agents/versions`.
#[derive(Debug, Serialize)]
pub struct AgentVersionRow {
    pub id: ServerId,
    pub hostname: String,
    pub display_name: Option<String>,
    pub status: AgentStatus,
    pub os: String,
    pub arch: String,
    pub agent_version: String,
    /// Older than `target`.
    pub outdated: bool,
    /// Newer than `target`: never updated or rolled back.
    pub ahead: bool,
    /// Outdated Linux node (the per-node Update button).
    pub updatable: bool,
    #[serde(flatten)]
    pub verdict: forge_nodes::agent_update_policy::NodeVerdict,
}

/// `GET /agents/versions`.
#[derive(Debug, Serialize)]
pub struct VersionsView {
    /// The agent version on offer.
    pub target: String,
    /// This server's own version.
    pub server: &'static str,
    pub outdated: usize,
    pub nodes: Vec<AgentVersionRow>,
}

/// Agent versions of the nodes you can see, with what an update would do.
pub async fn versions(State(state): State<NodesState>, caller: Caller) -> ApiResult<Json<VersionsView>> {
    let all = state.agent_updates.overview.nodes().await?;
    let allowed = caller.can_many(Action::View, all.iter().map(|n| EntityRef::server(n.server.id)).collect()).await;
    let target = state.agent_updates.target().to_owned();
    let nodes: Vec<AgentVersionRow> = all
        .into_iter()
        .zip(allowed)
        .filter(|(n, ok)| *ok && n.server.status != AgentStatus::Revoked)
        .map(|(n, _)| {
            let s = n.server;
            let outdated = is_outdated(&s.agent_version, &target);
            AgentVersionRow {
                ahead: is_ahead(&s.agent_version, &target),
                updatable: outdated && s.os.eq_ignore_ascii_case("linux"),
                outdated,
                id: s.id,
                hostname: s.hostname,
                display_name: s.display_name,
                status: s.status,
                os: s.os,
                arch: s.arch,
                agent_version: s.agent_version,
                verdict: n.verdict,
            }
        })
        .collect();
    let outdated = nodes.iter().filter(|n| n.outdated).count();

    Ok(Json(VersionsView { target, server: crate::VERSION, outdated, nodes }))
}
