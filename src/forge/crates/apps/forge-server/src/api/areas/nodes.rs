//! The nodes area's state: servers and enrollment, node facts and local
//! names, agent keys and updates, logins, processes and packages on a node,
//! clusters, the cluster fabric and Swarm membership.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_audit::AuditLog;
use forge_core::remote::RemoteConnector;
use forge_identity::IdentityService;
use forge_pki::CertificateAuthority;
use forge_secrets::Envelope;
use forge_ssh::SshUserCa;

use crate::platform::Platform;
use crate::reconcile::ServiceReconciler;
use crate::state::AppState;
use forge_nodes::agent_dist::AgentDist;
use forge_nodes::agent_keys::AgentKeys;
use forge_nodes::swarm::SwarmService;
use forge_telemetry::analytics_worker::MapsPublisher;
use forge_telemetry::metrics::Telemetry;

/// What the nodes handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct NodesState(Arc<NodesArea>);

/// The nodes area. Dereferences to the shared [`Platform`], whose store
/// access ends when the area moves into `forge-nodes` (S9).
#[derive(Debug)]
pub struct NodesArea {
    pub platform: Arc<Platform>,
    /// The nodes (servers) and their status.
    pub servers: Arc<dyn forge_core::ports::ServerRepository>,
    /// The SSH accounts saved for each node's terminal (D-078).
    pub logins: Arc<dyn forge_core::tags::NodeLoginRepository>,
    /// The facts nodes reported.
    pub facts: Arc<dyn forge_core::tags::FactsRepository>,
    /// Clusters and node membership.
    pub clusters: Arc<dyn forge_core::ports::ClusterRepository>,
    /// Cluster profiles (the K3s settings of a cluster).
    pub cluster_profiles: Arc<dyn forge_core::ports::ClusterProfileRepository>,
    /// The cluster fabric (WireGuard network) records.
    pub fabrics: Arc<dyn forge_core::ports::FabricRepository>,
    /// Workspaces and environments.
    pub tenancy: Arc<dyn forge_core::ports::TenancyRepository>,
    /// Packages installed on nodes and their releases.
    pub installations: Arc<dyn forge_core::ports::InstallationRepository>,
    /// Server-wide settings.
    pub settings: Arc<dyn forge_core::ports::SettingsRepository>,
    /// Sealed workspace secrets (SSH bootstrap credentials).
    pub secrets: Arc<dyn forge_core::ports::SecretRepository>,
    /// Enrollment tokens, targets and node certificates.
    pub enrollment: Arc<dyn forge_core::ports::EnrollmentRepository>,
    /// Users (the person an automatic update runs as).
    pub users: Arc<dyn forge_core::ports::UserRepository>,
    /// Tags on nodes.
    pub tags: Arc<dyn forge_core::tags::TagRepository>,
    /// Services and their instances.
    pub services: Arc<dyn forge_core::ports::ServiceRepository>,
    /// Compose stacks (local names of stack apps).
    pub stacks: Arc<dyn forge_core::stacks::StackRepository>,
    /// Job records (active updates and rollouts).
    pub job_records: Arc<dyn forge_core::ports::JobRepository>,
    /// Swarm membership records.
    pub swarm_members: Arc<dyn forge_core::swarm::SwarmRepository>,
    /// Whether a user holds a role or a profile in the workspace, for the
    /// lists any such user may open (clusters, the name suffix).
    pub reach: Arc<forge_identity::console_access::WorkspaceReach>,
    /// Cluster create, update and delete.
    pub cluster_service: Arc<forge_nodes::clusters::Clusters>,
    /// Enrolment tokens.
    pub enrolment: Arc<forge_nodes::enrolment::Enrolment>,
    /// Revoke, remove and rename, and the confirmation they need.
    pub revocation: Arc<forge_nodes::revocation::Revocation>,
    /// Accepting the hostname a node reports after a rename (D-293).
    pub hostnames: Arc<forge_nodes::hostname::Hostnames>,
    /// Assisted onboarding (probe, then bootstrap over SSH).
    pub onboarding: Arc<forge_nodes::onboarding::Onboarding>,
    /// App Store installs and package actions.
    pub packages: Arc<forge_nodes::packages::Packages>,
    /// Whether their services run, as the nodes report it (D-352).
    pub package_states: forge_nodes::package_states::PackageStateReports,
    /// Which versions of a package can be installed (D-323).
    pub package_versions: Arc<forge_nodes::package_versions::VersionCatalog>,
    /// The versions of a container service's image.
    pub image_versions: Arc<forge_nodes::package_versions::images::ImageVersions>,
    /// Package updates: upgrades, the update policy and the automatic pass.
    pub package_updates: Arc<forge_nodes::package_updates::PackageUpdates>,
    /// Quick commands on a node.
    pub commands: Arc<forge_nodes::commands::NodeCommands>,
    /// The cluster fabric's plan: save, apply, resync and remove.
    pub fabric: Arc<forge_nodes::fabric::Fabrics>,
    /// Fleet-wide local names and their sync to every node.
    pub names: Arc<forge_nodes::names::Names>,
    /// Keeps every member on its fabric plan.
    pub fabric_reconciler: Arc<forge_nodes::fabric::FabricReconciler>,
    pub audit: Arc<AuditLog>,
    pub authz: Arc<dyn forge_core::ports::Authorizer>,
    pub identity: IdentityService,
    /// Opens sealed values (SSH endpoint passwords, enrollment secrets).
    pub envelope: Envelope,
    /// Issues node certificates at enrollment.
    pub ca: Arc<CertificateAuthority>,
    /// The control-plane key agents pin and its rotation (D-167).
    pub agent_keys: Arc<AgentKeys>,
    /// Agent packages for install and update.
    pub dist: Arc<AgentDist>,
    /// Limits concurrent agent package downloads.
    pub downloads: Arc<tokio::sync::Semaphore>,
    /// Agent updates, rollouts and the automatic updates.
    pub agent_updates: Arc<forge_nodes::agent_updates::AgentUpdates>,
    pub ssh: Arc<dyn RemoteConnector>,
    pub ssh_ca: Arc<SshUserCa>,
    /// Latest node metrics in memory, for live facts.
    pub telemetry: Arc<Telemetry>,
    /// Swarm cluster membership (D-208: with the nodes).
    pub swarm: Arc<SwarmService>,
    /// Live events for the console.
    pub activity: Arc<forge_activity::ActivityFeed>,
    /// Cross-area: the telemetry worker's node map, refreshed when a node
    /// is added or removed.
    pub analytics_maps: Arc<MapsPublisher>,
    /// Cross-area: sign-in's login throttle, which guards the MFA code on
    /// node revoke and remove. S5 moves that check into `forge-identity`.
    pub sign_in: crate::api::areas::SignInState,
    /// Cross-area: the workloads reconciler, told when a node goes away.
    pub reconciler: Arc<ServiceReconciler>,
    /// Cross-area: the deployments feed, which records Swarm service deploys
    /// and rollbacks (D-286).
    pub deploy_log: forge_deploy_log::DeployLog,
}

impl NodesArea {
    /// Audits something Forge did on its own (no user caller).
    pub async fn audit_system(&self, action: &str, details: serde_json::Value) {
        self.audit_system_outcome(action, forge_core::model::AuditOutcome::Success, details).await;
    }

    /// [`NodesArea::audit_system`] with an explicit outcome (failures).
    pub async fn audit_system_outcome(
        &self,
        action: &str,
        outcome: forge_core::model::AuditOutcome,
        details: serde_json::Value,
    ) {
        crate::system_audit::record(&self.audit, action, outcome, details).await;
    }

    /// Tells the console that a node changed.
    pub fn publish(&self, change: forge_activity::NodeChange) {
        self.activity.node_changed(change);
    }
}

impl NodesState {
    /// Wraps the area.
    pub fn new(area: NodesArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for NodesState {
    type Target = NodesArea;

    fn deref(&self) -> &NodesArea {
        &self.0
    }
}

impl Deref for NodesArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for NodesState {
    fn from_ref(state: &AppState) -> Self {
        state.nodes.clone()
    }
}
