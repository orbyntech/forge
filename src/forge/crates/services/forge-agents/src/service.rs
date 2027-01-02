//! [`AgentPolicy`]: the agent-policy use cases over Forge's stores.

use std::str::FromStr;
use std::sync::Arc;

use forge_core::deploy::{DeploymentRepository, ReleaseRepository};
use forge_core::ids::{EnvironmentId, ProjectId, ServiceId, StackId};
use forge_core::model::{AgentConnection, Approval, ApprovalStatus, ConnectionScope};
use forge_core::ports::{
    ApprovalRepository, ApprovalSweep, ProjectRepository, Queued, ServerRepository, ServiceRepository,
    TenancyRepository,
};
use forge_core::stacks::StackRepository;
use forge_core::{Clock, DomainError, DomainResult, Timestamp, WorkspaceId};
use serde::Serialize;
use serde_json::Value;

use crate::facts::{self, Facts};
use crate::scope::{check_shape, unknown_entry};
use crate::target::{Target, TargetKind};
use crate::{
    APPROVAL_RETENTION_MS, APPROVAL_RUN_LIMIT_MS, APPROVAL_TTL_MS, DIRECT_KIND, MAX_PENDING_APPROVALS, QUEUED_KIND,
};

/// The stores and clock [`AgentPolicy`] reads.
#[derive(Clone)]
pub struct AgentPolicyPorts {
    pub stacks: Arc<dyn StackRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub projects: Arc<dyn ProjectRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub releases: Arc<dyn ReleaseRepository>,
    pub deployments: Arc<dyn DeploymentRepository>,
    pub approvals: Arc<dyn ApprovalRepository>,
    pub clock: Arc<dyn Clock>,
}

/// Decides where an agent's change lands, whether its connection may reach
/// it, and keeps the record of every change an agent asked for or ran.
#[derive(Clone)]
pub struct AgentPolicy {
    ports: AgentPolicyPorts,
}

impl std::fmt::Debug for AgentPolicyPorts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentPolicyPorts").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for AgentPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentPolicy").finish_non_exhaustive()
    }
}

/// A record by id, with a missing one as `None`.
pub(crate) fn found<T>(r: DomainResult<T>) -> DomainResult<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(DomainError::NotFound(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether a change waits for a person or runs directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// Waits for its owner's approval (status `pending`).
    Queued,
    /// Runs now in `auto` mode; recorded as claimed (`approved`) first
    /// (D-368).
    Direct,
}

/// One change an agent asked for, as the MCP endpoint planned it.
#[derive(Debug, Clone)]
pub struct Change<'a> {
    pub kind: ChangeKind,
    pub connection: &'a AgentConnection,
    /// The tool's name.
    pub tool: &'a str,
    /// The tool's title, for the summary people read.
    pub title: &'a str,
    /// HTTP method and URI of the REST request (under `/api/v1`).
    pub method: &'a str,
    pub uri: &'a str,
    pub body: Option<&'a Value>,
    /// The tool's arguments, without the operation key.
    pub arguments: &'a Value,
    pub target: &'a Target,
    /// The record the change names, for the names an approval shows.
    pub subject: (TargetKind, Option<&'a str>),
    pub mfa_required: bool,
    pub operation_key: Option<&'a str>,
}

/// What recording a change did.
#[derive(Debug, Clone, PartialEq)]
pub enum Recorded {
    /// A new record; the change waits (queued) or may run (direct).
    Created(Box<Approval>),
    /// The connection has [`MAX_PENDING_APPROVALS`] waiting, or is gone.
    Full,
    /// The connection asked for this change before with the same key: the
    /// first record, in its current state. Nothing runs again.
    Repeated(Box<Approval>),
    /// The key was used before for a different change.
    KeyReused,
}

/// How a change that ran ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Finish<'a> {
    /// It ran; what the agent may read of the result.
    Executed(&'a Value),
    /// It ran (the REST call succeeded) but the result could not be read.
    ExecutedUnread(&'a str),
    /// The REST call failed; the redacted message.
    Failed(&'a str),
}

impl AgentPolicy {
    /// The policy over these stores.
    #[must_use]
    pub const fn new(ports: AgentPolicyPorts) -> Self {
        Self { ports }
    }

    /// The target of a change. A malformed id or a missing record is
    /// [`Target::Unknown`]; a store failure is an error, so a change never
    /// runs because a lookup failed.
    pub async fn resolve(&self, kind: TargetKind, id: Option<&str>) -> DomainResult<Target> {
        let environment = match (kind, id) {
            (TargetKind::Stack, Some(id)) => match StackId::from_str(id) {
                Ok(s) => self.ports.stacks.get_stack(s).await?.map(|s| s.environment_id),
                Err(_) => None,
            },
            (TargetKind::Service, Some(id)) => match ServiceId::from_str(id) {
                Ok(s) => self.ports.services.get_service(s).await?.map(|s| s.environment_id),
                Err(_) => None,
            },
            _ => None,
        };

        let Some(environment) = environment else {
            return Ok(Target::Unknown);
        };

        let env = match self.ports.tenancy.get_environment(environment).await {
            Ok(env) => env,
            Err(DomainError::NotFound(_)) => return Ok(Target::Unknown),
            Err(e) => return Err(e),
        };

        Ok(if env.protected {
            Target::Protected { environment: env.id }
        } else {
            Target::Unprotected { environment: env.id }
        })
    }

    /// Whether a connection limited to `scope` may act on `target`. A target
    /// Forge cannot name is outside every scope (D-365).
    pub async fn in_scope(&self, scope: &ConnectionScope, target: &Target) -> DomainResult<bool> {
        match target.environment() {
            Some(id) => self.environment_in_scope(scope, id).await,
            None => Ok(false),
        }
    }

    /// Whether environment `id` is inside `scope`: named by it, or in one of
    /// its projects. A missing environment is outside (D-365).
    pub async fn environment_in_scope(&self, scope: &ConnectionScope, id: EnvironmentId) -> DomainResult<bool> {
        if scope.environments.contains(&id) {
            return Ok(true);
        }

        // Read again: the environment may have moved to another project.
        match self.ports.tenancy.get_environment(id).await {
            Ok(env) => Ok(scope.covers(&env)),
            Err(DomainError::NotFound(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Whether project `id` is one a scoped agent may see listed: named by
    /// the scope, or holding one of its environments. Bounded by the scope's
    /// own size limit.
    pub async fn project_in_scope(&self, scope: &ConnectionScope, id: ProjectId) -> DomainResult<bool> {
        if scope.projects.contains(&id) {
            return Ok(true);
        }

        for env in &scope.environments {
            match self.ports.tenancy.get_environment(*env).await {
                Ok(e) if e.project_id == Some(id) => return Ok(true),
                Ok(_) | Err(DomainError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }

        Ok(false)
    }

    /// Checks a scope a person chose on the consent page: not empty,
    /// bounded, and naming only projects and environments of `workspace`.
    /// Every id is reported the same way whether it is missing or elsewhere.
    pub async fn check_scope(&self, workspace: WorkspaceId, scope: &ConnectionScope) -> DomainResult<()> {
        check_shape(scope)?;

        for p in &scope.projects {
            match self.ports.projects.get_project(*p).await {
                Ok(p) if p.workspace_id == workspace => {}
                Ok(_) | Err(DomainError::NotFound(_)) => return Err(unknown_entry()),
                Err(e) => return Err(e),
            }
        }

        for e in &scope.environments {
            match self.ports.tenancy.get_environment(*e).await {
                Ok(env) if env.workspace_id == workspace => {}
                Ok(_) | Err(DomainError::NotFound(_)) => return Err(unknown_entry()),
                Err(e) => return Err(e),
            }
        }

        Ok(())
    }

    /// Whether a queued change's target is no longer what the person was
    /// shown: the stack moved, or its environment's protection changed.
    /// Records queued before targets were stored have none and count as
    /// unchanged (the person still decides each one).
    pub async fn target_changed(&self, approval: &Approval, kind: TargetKind, id: Option<&str>) -> DomainResult<bool> {
        let Some(stored) = approval.request.get("target").filter(|v| !v.is_null()) else {
            return Ok(false);
        };

        let stored: Target = serde_json::from_value(stored.clone()).map_err(DomainError::internal)?;
        let now = self.resolve(kind, id).await?;

        Ok(stored != now)
    }

    /// Expires, settles and drops approval records (D-073, D-366): pending
    /// ones past their deadline expire, claimed ones that never finished
    /// become `unknown`, and decided ones past retention go.
    pub async fn sweep(&self) -> DomainResult<u64> {
        let now = self.ports.clock.now();
        let sweep = ApprovalSweep {
            now,
            stale_before: Timestamp(now.0 - APPROVAL_RUN_LIMIT_MS),
            drop_before: Timestamp(now.0 - APPROVAL_RETENTION_MS),
        };

        self.ports.approvals.sweep_approvals(sweep).await
    }

    /// Waiting approvals per connection, after a sweep so only live ones
    /// count. The answer has one entry per id, in the same order.
    pub async fn pending_counts(&self, connections: &[&str]) -> DomainResult<Vec<u64>> {
        self.sweep().await?;

        let mut out = Vec::with_capacity(connections.len());

        for id in connections {
            out.push(self.ports.approvals.count_pending(id).await?);
        }

        Ok(out)
    }

    /// Records a change before anything runs. A queued change counts
    /// against the connection's pending cap; a direct one does not, but its
    /// operation key is checked under the same lock (D-366, D-368).
    pub async fn record(&self, change: &Change<'_>) -> DomainResult<Recorded> {
        self.sweep().await?;

        let (kind, id) = change.subject;
        let facts = facts::gather(&self.ports, kind, id, change.arguments).await?;
        let a = self.approval(change, &facts)?;

        let cap = match change.kind {
            ChangeKind::Queued => MAX_PENDING_APPROVALS,
            ChangeKind::Direct => u64::MAX,
        };

        let first = match self.ports.approvals.create_approval_capped(&a, cap).await? {
            Queued::Created => return Ok(Recorded::Created(Box::new(a))),
            Queued::Full => return Ok(Recorded::Full),
            Queued::Existing(first) => first,
        };

        // The same key names one change: same tool, same arguments.
        if first.action != change.tool || first.request.get("arguments") != Some(change.arguments) {
            return Ok(Recorded::KeyReused);
        }

        Ok(Recorded::Repeated(first))
    }

    /// Records how a change that ran ended. Only a claimed record (or one a
    /// sweep already called `unknown`) changes.
    pub async fn finish(&self, id: &str, outcome: Finish<'_>) -> DomainResult<()> {
        let (status, result, error) = match outcome {
            Finish::Executed(v) => (ApprovalStatus::Executed, Some(v), None),
            Finish::ExecutedUnread(m) => (ApprovalStatus::Executed, None, Some(m)),
            Finish::Failed(m) => (ApprovalStatus::Failed, None, Some(m)),
        };

        self.ports.approvals.finish_approval(id, status, result, error).await
    }

    /// The record for a change.
    fn approval(&self, c: &Change<'_>, facts: &Facts) -> DomainResult<Approval> {
        let now = self.ports.clock.now();
        let request = StoredRequest {
            method: c.method,
            uri: c.uri,
            body: c.body,
            arguments: c.arguments,
            target: c.target,
            facts,
        };
        let request = serde_json::to_value(request).map_err(DomainError::internal)?;
        let about = facts.line();
        let about = if about.is_empty() { format!("{} {}", c.method, c.uri) } else { about };
        let summary = format!("{}: {about}{}", c.title, c.target.note());

        let (kind, status, expires_at, decided_at, summary, mfa_required) = match c.kind {
            ChangeKind::Queued => (
                QUEUED_KIND,
                ApprovalStatus::Pending,
                Timestamp(now.0 + APPROVAL_TTL_MS),
                None,
                summary,
                c.mfa_required,
            ),
            ChangeKind::Direct => (
                DIRECT_KIND,
                ApprovalStatus::Approved,
                now,
                Some(now),
                format!("{summary} (ran directly in auto mode)"),
                false,
            ),
        };

        Ok(Approval {
            id: format!("ap_{}", forge_secrets::crypto::random_token::<12>()),
            kind: kind.into(),
            user_id: c.connection.user_id,
            connection_id: Some(c.connection.id.clone()),
            requester: c.connection.client_name.clone(),
            action: c.tool.into(),
            request,
            summary,
            mfa_required,
            status,
            created_at: now,
            expires_at,
            decided_by: None,
            decided_at,
            result: None,
            error: None,
            operation_key: c.operation_key.map(str::to_owned),
        })
    }
}

/// The request a record stores: what runs when it is approved, and the
/// target and names Forge resolved when it was asked for.
#[derive(Debug, Serialize)]
struct StoredRequest<'a> {
    method: &'a str,
    uri: &'a str,
    body: Option<&'a Value>,
    arguments: &'a Value,
    target: &'a Target,
    facts: &'a Facts,
}
