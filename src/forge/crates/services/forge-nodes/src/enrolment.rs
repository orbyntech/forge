//! Enrolment tokens: the one-time secrets a new node enrolls with. The
//! handler authorizes the scope and the cluster between these calls, and
//! audits the token it gets back. Unused tokens can be listed and revoked.

use std::sync::Arc;
use std::time::Duration;

use forge_core::model::{EnrollmentToken, PendingEnrollmentToken};
use forge_core::ports::{ClusterRepository, EnrollmentRepository, TenancyRepository};
use forge_core::{Clock, ClusterId, DomainError, EntityKind, EntityRef, EnvironmentId, Principal, WorkspaceId};
use forge_pki::CertificateAuthority;

use crate::agent_keys::AgentKeys;
use crate::error::{NodesError, NodesResult};

/// Most pending tokens one list returns.
pub const PENDING_TOKENS_LIMIT: u32 = 200;

/// What a new token is for.
#[derive(Debug, Clone)]
pub struct TokenRequest {
    pub workspace: WorkspaceId,
    pub environment_id: Option<EnvironmentId>,
    /// Validity in minutes, clamped to 1–1440; absent means 60.
    pub ttl_minutes: Option<u32>,
    /// The cluster the node joins when it enrolls.
    pub cluster_id: Option<ClusterId>,
    /// The expected host name, shown until the node enrolls.
    pub hostname: Option<String>,
    pub created_by: Principal,
}

/// A token just created.
#[derive(Debug, Clone)]
pub struct IssuedToken {
    pub token: EnrollmentToken,
    /// The secret as the person types it; shown once, never stored.
    pub display: String,
    /// The validity used, in minutes.
    pub ttl_minutes: u32,
}

/// The enrolment-token use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Enrolment {
    pub tenancy: Arc<dyn TenancyRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub enrollment: Arc<dyn EnrollmentRepository>,
    /// The CA whose fingerprint the token carries.
    pub ca: Arc<CertificateAuthority>,
    /// The control-plane key the token pins (D-167).
    pub agent_keys: Arc<AgentKeys>,
    pub clock: Arc<dyn Clock>,
}

impl Enrolment {
    /// The scope a token is created in: its environment, else the
    /// workspace. Refuses an environment of another workspace.
    pub async fn token_scope(&self, workspace: WorkspaceId, env: Option<EnvironmentId>) -> NodesResult<EntityRef> {
        let Some(env) = env else {
            return Ok(EntityRef::new(EntityKind::Workspace, workspace));
        };

        if self.tenancy.get_environment(env).await?.workspace_id != workspace {
            return Err(NodesError::bad_request("environment belongs to another org"));
        }

        Ok(EntityRef::new(EntityKind::Environment, env))
    }

    /// Refuses a cluster of another workspace.
    pub async fn check_cluster(&self, workspace: WorkspaceId, cluster: ClusterId) -> NodesResult<()> {
        crate::clusters::check_in_workspace(self.clusters.as_ref(), workspace, cluster).await
    }

    /// Creates a token, storing only its hash, and records its cluster and
    /// host name when it has them.
    ///
    /// Not atomic: a failure after the token is stored leaves a token with
    /// no target, which enrolls the node with no cluster; the caller gets
    /// the error and never sees the secret, so the token is never used.
    pub async fn create_token(&self, req: &TokenRequest) -> NodesResult<IssuedToken> {
        let ttl = req.ttl_minutes.unwrap_or(60).clamp(1, 1440);
        let generated =
            forge_pki::enrollment::generate(self.ca.fingerprint(), Some(&self.agent_keys.current_fingerprint()));
        let token = EnrollmentToken {
            id: forge_secrets::crypto::random_token::<9>(),
            workspace_id: req.workspace,
            environment_id: req.environment_id,
            token_hash: generated.secret_hash,
            created_by: req.created_by.clone(),
            expires_at: self.clock.now().plus(Duration::from_secs(u64::from(ttl) * 60)),
            used_at: None,
            server_id: None,
        };
        let hostname = req.hostname.as_deref().map(str::trim).filter(|h| !h.is_empty() && h.len() <= 253);
        self.enrollment.create_token(&token).await?;

        if req.cluster_id.is_some() || hostname.is_some() {
            self.enrollment.put_enrollment_target(&token.id, req.cluster_id, hostname, self.clock.now()).await?;
        }

        Ok(IssuedToken { token, display: generated.display, ttl_minutes: ttl })
    }

    /// The workspace's unused tokens that have not expired, at most
    /// [`PENDING_TOKENS_LIMIT`].
    pub async fn pending_tokens(&self, workspace: WorkspaceId) -> NodesResult<Vec<PendingEnrollmentToken>> {
        let now = self.clock.now();

        Ok(self.enrollment.list_pending_tokens(workspace, now, PENDING_TOKENS_LIMIT).await?)
    }

    /// One token of the workspace; `NotFound` for a token of another
    /// workspace, so its existence is not revealed.
    pub async fn token(&self, workspace: WorkspaceId, id: &str) -> NodesResult<EnrollmentToken> {
        match self.enrollment.get_token(id).await? {
            Some(t) if t.workspace_id == workspace => Ok(t),
            _ => Err(DomainError::NotFound(format!("enrollment token {id}")).into()),
        }
    }

    /// Revokes an unused token (as read with [`Enrolment::token`]): it can
    /// no longer enroll a node. `Conflict` when it was already used or has
    /// expired.
    pub async fn revoke_token(&self, token: &EnrollmentToken) -> NodesResult<()> {
        if self.enrollment.expire_token(&token.id, self.clock.now()).await? {
            return Ok(());
        }

        let why = if token.used_at.is_some() { "has already enrolled a node" } else { "has already expired" };

        Err(DomainError::Conflict(format!("enrollment token {} {why}", token.id)).into())
    }
}
