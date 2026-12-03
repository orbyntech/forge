//! The production guard for AI connector changes (D-210).
//!
//! A change an agent asks for in `auto` mode runs directly only when Forge
//! can show that it touches no protected environment. The answer comes from
//! Forge's own records (the stack's environment and that environment's
//! `protected` flag), never from the agent's arguments or a name.
//!
//! The same records decide whether a connection limited to some projects
//! and environments (its scope) may act on a target.

use std::str::FromStr;

use forge_core::ids::{ServiceId, StackId};
use forge_core::model::ConnectionScope;
use forge_core::ports::{ProjectRepository, ServiceRepository, TenancyRepository};
use forge_core::stacks::StackRepository;
use forge_core::{DomainError, DomainResult, EnvironmentId};
use serde::{Deserialize, Serialize};

/// Where a change lands, as far as Forge can tell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "class", rename_all = "snake_case")]
pub enum Target {
    /// One environment that is not protected.
    Unprotected { environment: EnvironmentId },
    /// One protected (production) environment.
    Protected { environment: EnvironmentId },
    /// Forge cannot name a single environment (a job, a missing stack, a
    /// tool with no environment): treated like production.
    Unknown,
}

impl Target {
    /// Whether the change may run without a person in `auto` mode.
    #[must_use]
    pub const fn auto_safe(&self) -> bool {
        matches!(self, Self::Unprotected { .. })
    }

    /// The environment named, if any.
    #[must_use]
    pub const fn environment(&self) -> Option<EnvironmentId> {
        match self {
            Self::Unprotected { environment } | Self::Protected { environment } => Some(*environment),
            Self::Unknown => None,
        }
    }
}

/// What a tool's target is keyed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    /// The `id` argument names a stack.
    Stack,
    /// The `id` argument names a service (MCP-06 lifecycle tools).
    Service,
    /// No resolver: every change of this tool counts as [`Target::Unknown`].
    None,
}

/// Resolves targets from the stores.
pub struct Guard<'a> {
    pub stacks: &'a dyn StackRepository,
    pub services: &'a dyn ServiceRepository,
    pub tenancy: &'a dyn TenancyRepository,
}

impl Guard<'_> {
    /// The target of a change. A malformed id or a missing record is
    /// [`Target::Unknown`]; a store failure is an error, so a change never
    /// runs because a lookup failed.
    pub async fn resolve(&self, kind: TargetKind, id: Option<&str>) -> DomainResult<Target> {
        let environment = match (kind, id) {
            (TargetKind::Stack, Some(id)) => match StackId::from_str(id) {
                Ok(s) => self.stacks.get_stack(s).await?.map(|s| s.environment_id),
                Err(_) => None,
            },
            (TargetKind::Service, Some(id)) => match ServiceId::from_str(id) {
                Ok(s) => self.services.get_service(s).await?.map(|s| s.environment_id),
                Err(_) => None,
            },
            _ => None,
        };

        let Some(environment) = environment else {
            return Ok(Target::Unknown);
        };

        let env = self.tenancy.get_environment(environment).await?;

        Ok(if env.protected {
            Target::Protected { environment: env.id }
        } else {
            Target::Unprotected { environment: env.id }
        })
    }

    /// Whether a connection limited to `scope` may act on `target`. A target
    /// Forge cannot name is outside every scope (D-211).
    pub async fn in_scope(&self, scope: &ConnectionScope, target: &Target) -> DomainResult<bool> {
        let Some(id) = target.environment() else {
            return Ok(false);
        };

        if scope.environments.contains(&id) {
            return Ok(true);
        }

        // Read again: the environment may have moved to another project.
        let env = self.tenancy.get_environment(id).await?;

        Ok(scope.covers(&env))
    }
}

/// Checks a scope a person chose on the consent page: not empty, bounded,
/// and naming only projects and environments of `workspace`. Every id is
/// reported the same way whether it is missing or elsewhere.
pub async fn check_scope(
    tenancy: &dyn TenancyRepository,
    projects: &dyn ProjectRepository,
    workspace: forge_core::WorkspaceId,
    scope: &ConnectionScope,
) -> DomainResult<()> {
    let unknown = || DomainError::Invalid("the scope names an unknown project or environment".into());

    if scope.is_empty() {
        return Err(DomainError::Invalid("choose at least one project or environment".into()));
    }

    if scope.projects.len() + scope.environments.len() > ConnectionScope::MAX_ENTRIES {
        return Err(DomainError::Invalid(format!(
            "a scope names at most {} projects and environments",
            ConnectionScope::MAX_ENTRIES
        )));
    }

    for p in &scope.projects {
        match projects.get_project(*p).await {
            Ok(p) if p.workspace_id == workspace => {}
            Ok(_) | Err(DomainError::NotFound(_)) => return Err(unknown()),
            Err(e) => return Err(e),
        }
    }

    for e in &scope.environments {
        match tenancy.get_environment(*e).await {
            Ok(env) if env.workspace_id == workspace => {}
            Ok(_) | Err(DomainError::NotFound(_)) => return Err(unknown()),
            Err(e) => return Err(e),
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_unprotected_environment_is_auto_safe() {
        let e = EnvironmentId::new();
        assert!(Target::Unprotected { environment: e }.auto_safe());
        assert!(!Target::Protected { environment: e }.auto_safe());
        assert!(!Target::Unknown.auto_safe());
    }

    #[test]
    fn targets_round_trip_in_the_stored_request() {
        let e = EnvironmentId::new();

        for t in [Target::Unprotected { environment: e }, Target::Protected { environment: e }, Target::Unknown] {
            let v = serde_json::to_value(&t).unwrap_or_default();
            assert_eq!(serde_json::from_value::<Target>(v).ok(), Some(t));
        }
    }
}
