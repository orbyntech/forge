//! `GET /api/v1/mcp/status`: what the console's AI integrations page shows
//! (D-294). Every check runs inside Forge: Forge never calls out to learn
//! whether an AI provider can reach it.

use std::collections::BTreeMap;
use std::net::IpAddr;

use axum::Json;
use axum::extract::State;
use forge_core::model::AgentMode;
use forge_core::{Action, EntityRef};
use serde::Serialize;

use crate::api::areas::ConnectorsState;
use crate::api::connectors::resource_url;
use crate::auth::Caller;
use crate::error::ApiResult;

/// Which local check a [`Check`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckId {
    /// `[mcp] enabled`.
    Enabled,
    /// A pinned public address exists.
    PublicUrl,
    /// That address uses https.
    Https,
    /// That address is not loopback, link-local or private.
    ReachableName,
}

/// One local check of the MCP setup.
#[derive(Debug, Serialize)]
pub struct Check {
    id: CheckId,
    ok: bool,
    detail: String,
}

/// What a holder of `user.manage` also sees.
#[derive(Debug, Serialize)]
pub struct AdminStatus {
    registrations_per_hour: u64,
    audit_reads: bool,
    preview_tools: bool,
    lifecycle_tools: bool,
    metadata_allow_local: bool,
    active_connections: usize,
    pending_approvals: u64,
}

/// The MCP setup for the console.
#[derive(Debug, Serialize)]
pub struct McpStatus {
    enabled: bool,
    url: Option<String>,
    max_mode: AgentMode,
    checks: Vec<Check>,
    /// Waiting approvals for each of the caller's own live connections.
    pending_by_connection: BTreeMap<String, u64>,
    admin: Option<AdminStatus>,
}

fn check(id: CheckId, ok: bool, detail: &str) -> Check {
    Check { id, ok, detail: detail.to_owned() }
}

/// Checks made from Forge's own settings only.
fn local_checks(enabled: bool, url: Option<&str>) -> Vec<Check> {
    let mut checks = vec![if enabled {
        check(CheckId::Enabled, true, "[mcp] enabled = true")
    } else {
        check(CheckId::Enabled, false, "turned off: set [mcp] enabled = true in forge.toml and restart Forge")
    }];

    let Some(url) = url else {
        checks.push(check(
            CheckId::PublicUrl,
            false,
            "no pinned public address: set it under Settings > Server, or public_url in forge.toml",
        ));

        return checks;
    };

    checks.push(check(CheckId::PublicUrl, true, url));

    // An unparsable address has no host, so it counts as not local; the
    // https check still fails it unless it starts with https.
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned));
    let local = host.is_some_and(|h| local_host(&h));

    checks.push(if url.starts_with("https://") {
        check(CheckId::Https, true, "served over https")
    } else {
        check(CheckId::Https, false, "not https: cloud AI apps (Claude, ChatGPT, Gemini) refuse plain http")
    });
    checks.push(if local {
        check(
            CheckId::ReachableName,
            false,
            "a loopback or private address: only apps on this network (Claude Code, Gemini CLI, IDEs) reach it",
        )
    } else {
        check(CheckId::ReachableName, true, "a public name; whether AI providers reach it is not checked from here")
    });

    checks
}

/// Loopback, link-local or private (RFC 1918, unique local).
fn local_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }

    match host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        Ok(IpAddr::V6(v6)) => {
            let first = v6.segments()[0];

            v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
        Err(_) => false,
    }
}

/// `GET /api/v1/mcp/status`: the address and local checks for any signed-in
/// person, the counts of their own waiting approvals, and settings and
/// totals for `user.manage`. It changes nothing, so it is not audited.
pub async fn status(State(state): State<ConnectorsState>, caller: Caller) -> ApiResult<Json<McpStatus>> {
    let mcp = &state.config.mcp;

    // An unpinned address is a check result here, not an error.
    let url = resource_url(&state).ok();
    let checks = local_checks(mcp.enabled, url.as_deref());

    let own: Vec<_> = state
        .identity
        .list_connections(Some(caller.session.user.id))
        .await?
        .into_iter()
        .filter(|c| c.revoked_at.is_none())
        .collect();
    let ids: Vec<&str> = own.iter().map(|c| c.id.as_str()).collect();
    let counts = state.agents.pending_counts(&ids).await?;
    let pending_by_connection = ids.iter().map(|id| (*id).to_owned()).zip(counts).collect();

    let admin = if caller.can(Action::UserManage, EntityRef::platform()).await {
        let active: Vec<_> =
            state.identity.list_connections(None).await?.into_iter().filter(|c| c.revoked_at.is_none()).collect();
        let ids: Vec<&str> = active.iter().map(|c| c.id.as_str()).collect();
        let pending = state.agents.pending_counts(&ids).await?.iter().sum();

        Some(AdminStatus {
            registrations_per_hour: mcp.registrations_per_hour,
            audit_reads: mcp.audit_reads,
            preview_tools: mcp.preview_tools,
            lifecycle_tools: mcp.lifecycle_tools,
            metadata_allow_local: mcp.metadata_allow_local,
            active_connections: active.len(),
            pending_approvals: pending,
        })
    } else {
        None
    };

    Ok(Json(McpStatus { enabled: mcp.enabled, url, max_mode: mcp.max_mode, checks, pending_by_connection, admin }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_addresses_are_recognised() {
        for h in ["localhost", "127.0.0.1", "10.1.2.3", "192.168.0.9", "169.254.1.1", "[::1]", "fd00::1", "fe80::1"] {
            assert!(local_host(h), "{h}");
        }

        for h in ["forge.example.com", "192.0.2.10", "2001:db8::1"] {
            assert!(!local_host(h), "{h}");
        }
    }

    #[test]
    fn checks_name_what_is_missing() {
        let off = local_checks(false, None);
        assert_eq!(off.iter().map(|c| (c.id, c.ok)).collect::<Vec<_>>(), [
            (CheckId::Enabled, false),
            (CheckId::PublicUrl, false)
        ]);

        let plain = local_checks(true, Some("http://192.168.1.5:8080"));
        assert!(plain.iter().any(|c| c.id == CheckId::Https && !c.ok));
        assert!(plain.iter().any(|c| c.id == CheckId::ReachableName && !c.ok));

        let good = local_checks(true, Some("https://forge.example.com"));
        assert!(good.iter().all(|c| c.ok));
    }
}
