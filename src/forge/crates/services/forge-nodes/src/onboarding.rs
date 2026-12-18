//! Assisted onboarding: probing a host's SSH key, then sealing the
//! credential in the vault and starting `node.bootstrap`. The handler
//! authorizes the scope and the environment between these calls.

use std::sync::Arc;
use std::time::Duration;

use forge_core::model::{Job, NewJob, SecretRecord};
use forge_core::ports::{ClusterRepository, SecretRepository, TenancyRepository};
use forge_core::remote::{HostKeyInfo, RemoteAuth, RemoteConnector, RemoteTarget};
use forge_core::{
    AuthzContext, Clock, ClusterId, DomainError, EntityKind, EntityRef, EnvironmentId, Principal, SecretId, WorkspaceId,
};
use forge_jobs::JobEngine;
use forge_secrets::Envelope;
use serde::Deserialize;

use crate::error::{NodesError, NodesResult};
use crate::jobs::node_bootstrap::{self, BootstrapCredential, BootstrapPayload, BootstrapUrls, secret_aad};

/// How long an unkept bootstrap credential may live in the vault.
const CREDENTIAL_TTL: Duration = Duration::from_secs(3600);

/// The SSH port when none is given.
pub fn default_port() -> u16 {
    22
}

// The body of `POST /nodes/onboard`. No doc comment: the OpenAPI document
// shows the schema as it was when the type lived in the API.
#[derive(Deserialize, schemars::JsonSchema)]
pub struct OnboardRequest {
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub username: String,
    /// The fingerprint the user confirmed after the probe.
    pub host_key_fingerprint: String,
    #[schemars(with = "serde_json::Value")]
    pub auth: RemoteAuth,
    #[serde(default)]
    pub sudo_password: Option<String>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub cluster_id: Option<ClusterId>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub environment_id: Option<EnvironmentId>,
    #[serde(default)]
    pub keep_credential: bool,
    #[serde(default)]
    pub hostname: Option<String>,
    /// Terminal account the installer creates (D-078); none when empty.
    #[serde(default)]
    pub terminal_account: Option<String>,
    /// Passwordless sudo for that account.
    #[serde(default)]
    pub terminal_account_sudo: bool,
}

// By hand: the credential and the sudo password never reach a log.
impl std::fmt::Debug for OnboardRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OnboardRequest")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("host_key_fingerprint", &self.host_key_fingerprint)
            .field("cluster_id", &self.cluster_id)
            .field("environment_id", &self.environment_id)
            .field("keep_credential", &self.keep_credential)
            .finish_non_exhaustive()
    }
}

/// An onboarding request after the handler authorized it.
#[derive(Debug)]
pub struct Onboard {
    pub workspace: WorkspaceId,
    /// The scope it was authorized on (the job's resource).
    pub scope: EntityRef,
    pub request: OnboardRequest,
    /// The addresses the node is told to use.
    pub urls: BootstrapUrls,
    pub principal: Principal,
    pub context: AuthzContext,
}

/// A started onboarding.
#[derive(Debug, Clone)]
pub struct Onboarded {
    pub job: Job,
    pub target: RemoteTarget,
}

/// The onboarding use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct Onboarding {
    pub tenancy: Arc<dyn TenancyRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    /// The vault the bootstrap credential is sealed in.
    pub secrets: Arc<dyn SecretRepository>,
    pub envelope: Envelope,
    pub ssh: Arc<dyn RemoteConnector>,
    pub jobs: Arc<JobEngine>,
    pub clock: Arc<dyn Clock>,
}

impl Onboarding {
    /// The scope of an onboarding: the target cluster if given, else the
    /// workspace. Refuses a cluster of another workspace.
    pub async fn scope(&self, ws: WorkspaceId, cluster: Option<ClusterId>) -> NodesResult<EntityRef> {
        self.tenancy.get_workspace(ws).await?;

        match cluster {
            Some(c) => {
                crate::clusters::check_in_workspace(self.clusters.as_ref(), ws, c).await?;

                Ok(EntityRef::new(EntityKind::Cluster, c))
            }
            None => Ok(EntityRef::new(EntityKind::Workspace, ws)),
        }
    }

    /// Refuses an environment of another workspace.
    pub async fn check_environment(&self, ws: WorkspaceId, env: EnvironmentId) -> NodesResult<()> {
        if self.tenancy.get_environment(env).await?.workspace_id != ws {
            return Err(NodesError::bad_request("environment belongs to another workspace"));
        }

        Ok(())
    }

    /// Fetches a host's SSH key so the person can confirm it; no
    /// credential is sent. Returns the checked host and the key.
    pub async fn probe(&self, host: &str, port: u16) -> NodesResult<(String, HostKeyInfo)> {
        let host = valid_host(host)?;
        let info = self.ssh.probe(&host, port).await?;

        Ok((host, info))
    }

    /// Seals the credential in the vault and starts `node.bootstrap`.
    ///
    /// Compensates: when the job cannot be submitted, the sealed credential
    /// is deleted again (best effort; an unkept one also expires).
    pub async fn onboard(&self, o: Onboard) -> NodesResult<Onboarded> {
        let req = o.request;

        if !req.host_key_fingerprint.starts_with("SHA256:") {
            return Err(NodesError::bad_request("confirm the host key fingerprint from the probe first"));
        }

        let account = terminal_account(req.terminal_account.as_deref())?;
        let target = RemoteTarget {
            host: valid_host(&req.host)?,
            port: req.port,
            username: valid_user(&req.username)?,
            host_key_fingerprint: req.host_key_fingerprint.clone(),
        };

        let secret_id = SecretId::new();
        let cred = BootstrapCredential { auth: req.auth, sudo_password: req.sudo_password };
        let plain = serde_json::to_vec(&cred).map_err(DomainError::internal)?;
        let sealed = self.envelope.seal(&plain, &secret_aad(secret_id)).map_err(DomainError::internal)?;
        let payload = BootstrapPayload {
            workspace_id: o.workspace,
            target: target.clone(),
            secret_id,
            cluster_id: req.cluster_id,
            environment_id: req.environment_id,
            keep_credential: req.keep_credential,
            hostname: req.hostname.map(|h| h.chars().take(63).collect()),
            terminal_account_sudo: account.is_some() && req.terminal_account_sudo,
            terminal_account: account,
            urls: Some(o.urls),
        };

        // Serialise before storing the credential: nothing between the store and
        // the submit may fail without the compensation below.
        let payload = serde_json::to_value(&payload).map_err(DomainError::internal)?;

        let now = self.clock.now();
        self.secrets
            .put_secret(&SecretRecord {
                id: secret_id,
                workspace_id: o.workspace,
                kind: "ssh.bootstrap".into(),
                label: format!("{}@{}:{}", target.username, target.host, target.port),
                sealed,
                // Kept credentials still need deliberate deletion; others expire.
                expires_at: if req.keep_credential { None } else { Some(now.plus(CREDENTIAL_TTL)) },
                created_by: o.principal.clone(),
                created_at: now,
            })
            .await?;

        let job = self
            .jobs
            .submit(NewJob {
                kind: node_bootstrap::KIND.into(),
                workspace_id: Some(o.workspace),
                resource: o.scope,
                principal: o.principal,
                context: o.context,
                idempotency_key: None,
                payload,
                max_attempts: 3,
            })
            .await;

        let job = match job {
            Ok(j) => j,
            Err(e) => {
                // Compensation: the job never starts, so its credential goes.
                // A failed delete leaves it to expire (or to manual deletion
                // when kept); the submit error is what the caller needs.
                let _ = self.secrets.delete_secret(secret_id).await;

                return Err(e.into());
            }
        };

        Ok(Onboarded { job, target })
    }
}

/// A host name or address, checked.
pub fn valid_host(h: &str) -> NodesResult<String> {
    let h = h.trim();
    let ok = !h.is_empty()
        && h.len() <= 253
        && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));

    if ok { Ok(h.to_owned()) } else { Err(NodesError::bad_request("invalid host")) }
}

fn valid_user(u: &str) -> NodesResult<String> {
    let ok = !u.is_empty()
        && u.len() <= 32
        && u.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.'));
    if ok { Ok(u.to_owned()) } else { Err(NodesError::bad_request("invalid username")) }
}

/// A requested terminal account, checked; `None` when not asked for.
pub fn terminal_account(name: Option<&str>) -> NodesResult<Option<String>> {
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        None => Ok(None),
        Some(n) if forge_core::tags::valid_account_name(n) => Ok(Some(n.to_owned())),
        Some(n) => Err(NodesError::bad_request(format!(
            "terminal account `{n}` is not allowed: use 1-32 of a-z, 0-9, `_` and `-`, starting with a letter or `_`, and not a system name"
        ))),
    }
}
