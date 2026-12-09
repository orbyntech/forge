//! The ingress area's state: sites and their edges, routing, ingress
//! profiles and DNS, TLS certificates and their renewal, site traffic.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_core::ports::{ResourceResolver, RoleBindingRepository};
use forge_ingress::tls_certificates::Certificates;
use forge_secrets::Envelope;

use crate::platform::Platform;
use crate::state::AppState;
use forge_telemetry::metrics::Telemetry;

/// What the ingress handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct IngressState(Arc<IngressArea>);

/// The ingress area. Dereferences to the shared [`Platform`], whose store
/// access ends when the area moves into `forge-ingress` (S10).
#[derive(Debug)]
pub struct IngressArea {
    pub platform: Arc<Platform>,
    pub audit: Arc<AuditLog>,
    /// Opens sealed certificate keys.
    pub envelope: Envelope,
    /// Ingress endpoint checks: static roots and basic-auth users (D-169).
    pub endpoints: Arc<crate::endpoints::EndpointService>,
    /// Uploaded TLS certificates.
    pub certificates: Arc<Certificates>,
    /// Role bindings and the resource resolver, for the workspace-member
    /// check of the certificate list.
    pub bindings: Arc<dyn RoleBindingRepository>,
    pub resolver: Arc<dyn ResourceResolver>,
    /// Edge traffic samples, for site traffic.
    pub telemetry: Arc<Telemetry>,
    /// Cluster ingress profiles and their DNS.
    pub profiles: Arc<forge_ingress::profiles::Profiles>,
    /// Routing: how edges reach a site's targets.
    pub routing: Arc<forge_ingress::routing::Routing>,
    /// Sites: their storage, edges, upstreams and node commands.
    pub sites: Arc<forge_ingress::sites::Sites>,
}

impl IngressArea {
    /// Audits something Forge did on its own (no user caller).
    pub async fn audit_system(&self, action: &str, details: serde_json::Value) {
        self.audit_system_outcome(action, forge_core::model::AuditOutcome::Success, details).await;
    }

    /// [`IngressArea::audit_system`] with an explicit outcome (failures).
    pub async fn audit_system_outcome(
        &self,
        action: &str,
        outcome: forge_core::model::AuditOutcome,
        details: serde_json::Value,
    ) {
        crate::system_audit::record(&self.audit, action, outcome, details).await;
    }
}

impl IngressState {
    /// Wraps the area.
    pub fn new(area: IngressArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for IngressState {
    type Target = IngressArea;

    fn deref(&self) -> &IngressArea {
        &self.0
    }
}

impl Deref for IngressArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for IngressState {
    fn from_ref(state: &AppState) -> Self {
        state.ingress.clone()
    }
}
