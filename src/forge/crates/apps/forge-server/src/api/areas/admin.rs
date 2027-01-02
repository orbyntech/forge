//! The server administration area's state: settings and API keys, server
//! settings, the server's own update, the audit log, jobs, the event
//! stream, plugins, pins, the credential vault, onboarding, approvals and
//! the console's start-up metadata.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_identity::IdentityService;
use forge_plugin_host::PluginHost;
use forge_secrets::Envelope;

use crate::api::areas::{NodesState, SignInState, TenancyState};
use crate::platform::Platform;
use crate::state::AppState;
use forge_remote::remote_sessions::RemoteSessions;

/// What the administration handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct AdminState(Arc<AdminArea>);

/// The administration area. Dereferences to the shared [`Platform`]. These
/// modules stay in `forge-server` (`ARCHITECTURE.md` section 7).
#[derive(Debug)]
pub struct AdminArea {
    pub platform: Arc<Platform>,
    /// The audit log and its verification.
    pub audit: Arc<AuditLog>,
    /// Accounts, for the session check of the approval replay.
    pub identity: IdentityService,
    /// Seals vault items and settings secrets.
    pub envelope: Envelope,
    /// Live events: the event stream and its history.
    pub activity: Arc<forge_activity::ActivityFeed>,
    /// Signed WASM plugins.
    pub plugins: Arc<PluginHost>,
    /// Per-user pins in the console sidebar.
    pub pins: Arc<crate::pins::PinService>,
    /// The SMTP server Forge sends account mail through (#57).
    pub system_email: forge_identity::system_email::SystemEmail,
    /// The console's name, titles and logo (D-299).
    pub branding: forge_identity::branding::Branding,
    /// The main data store: its figures and clearing it (D-358).
    pub datastore: forge_datastore::DataStoreAdmin,
    /// The time zone emails show times in (D-304).
    pub timezone: forge_identity::timezone::Timezone,
    /// Cross-area: sign-in, for the password-reset rate limit and whether
    /// recovery and SSO are offered (S5 findings).
    pub sign_in: SignInState,
    /// Cross-area: tenancy, whose sign-out broadcast ends event streams.
    pub tenancy: TenancyState,
    /// Cross-area: remote access, to end the sessions of a revoked API key.
    pub remote_sessions: RemoteSessions,
    /// Cross-area: nodes, to follow agent updates after a server update.
    pub nodes: NodesState,
    /// Approval records and the target and scope re-checks on approve
    /// (D-364 to D-368).
    pub agents: forge_agents::AgentPolicy,
}

impl AdminState {
    /// Wraps the area.
    pub fn new(area: AdminArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for AdminState {
    type Target = AdminArea;

    fn deref(&self) -> &AdminArea {
        &self.0
    }
}

impl Deref for AdminArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for AdminState {
    fn from_ref(state: &AppState) -> Self {
        state.admin.clone()
    }
}
