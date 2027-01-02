//! The connectors area's state: the OAuth authorization server, connector
//! registration and consent, device sign-in (RFC 8628) and the MCP
//! endpoint.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_identity::IdentityService;

use crate::api::areas::SignInState;
use crate::platform::Platform;
use crate::state::AppState;

/// What the connector handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct ConnectorsState(Arc<ConnectorsArea>);

/// The connectors area. Dereferences to the shared [`Platform`].
#[derive(Debug)]
pub struct ConnectorsArea {
    pub platform: Arc<Platform>,
    /// Records connector and device sign-in events.
    pub audit: Arc<AuditLog>,
    /// OAuth clients, codes, tokens and agent connections.
    pub identity: IdentityService,
    /// Connector sign-ins waiting for consent (issue #6).
    pub consents: crate::api::connectors::ConsentRequests,
    /// Device sign-ins waiting for approval (RFC 8628).
    pub device_requests: crate::api::device::DeviceRequests,
    /// Per-connection limits on MCP tool calls.
    pub mcp_limits: crate::api::mcp::McpLimits,
    /// Per-person limits on reading connectors' metadata documents (D-363).
    pub metadata_fetches: crate::api::mcp::McpLimits,
    /// Targets, scopes and the records of agents' changes (D-364 to D-368).
    pub agents: forge_agents::AgentPolicy,
    /// Cross-area: sign-in, whose login throttle also guards device-code
    /// approval (an S5 finding).
    pub sign_in: SignInState,
}

impl ConnectorsState {
    /// Wraps the area.
    pub fn new(area: ConnectorsArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for ConnectorsState {
    type Target = ConnectorsArea;

    fn deref(&self) -> &ConnectorsArea {
        &self.0
    }
}

impl Deref for ConnectorsArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for ConnectorsState {
    fn from_ref(state: &AppState) -> Self {
        state.connectors.clone()
    }
}
