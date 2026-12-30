//! Alert rule management (#11, D-087): the checks a rule passes before it
//! is saved, and its revisions.

use std::sync::Arc;

use crate::certificates::{WatchedCertificates, check_scope_ids};
use forge_core::alerts::{AlertRepository, AlertRule, MAX_RULE_NAME, RuleScope, Severity};
use forge_core::observation::ObservationQuery;
use forge_core::ports::{InstallationRepository, ResourceResolver, ServerRepository, TenancyRepository};
use forge_core::{AlertRuleId, Clock, DomainError, DomainResult, Principal, WorkspaceId};

use crate::catalog;

/// Longest rule description, in characters.
const MAX_DESCRIPTION: usize = 2000;
/// Most ids one scope may name.
const MAX_SCOPE_IDS: usize = 500;

/// A rule as an operator writes it.
#[derive(Debug, Clone)]
pub struct RuleDraft {
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub severity: Severity,
    pub scope: RuleScope,
    /// Observation subject, e.g. `node.agent.status`.
    pub subject: String,
    /// The condition: `{trigger, mode, recovery}`.
    pub spec: serde_json::Value,
}

/// A subject: lowercase dotted segments of `[a-z0-9_-]`, at most 128 bytes
/// (the observation subject rule, D-085).
#[must_use]
pub fn valid_subject(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.split('.').all(|seg| {
            !seg.is_empty()
                && seg.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        })
}

fn invalid(m: impl Into<String>) -> DomainError {
    DomainError::Invalid(m.into())
}

/// Alert rules of a workspace: list, check, create, revise and delete.
#[derive(Debug, Clone)]
pub struct AlertRules {
    pub alerts: Arc<dyn AlertRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub installations: Arc<dyn InstallationRepository>,
    pub certificates: WatchedCertificates,
    pub observations: Arc<dyn ObservationQuery>,
    pub resolver: Arc<dyn ResourceResolver>,
    pub clock: Arc<dyn Clock>,
    /// `[alerts] max_rules_per_workspace`.
    pub max_per_workspace: usize,
}

impl AlertRules {
    /// The rules of `ws`.
    pub async fn list(&self, ws: WorkspaceId) -> DomainResult<Vec<AlertRule>> {
        self.alerts.list_rules(Some(ws)).await
    }

    /// One rule.
    pub async fn get(&self, id: AlertRuleId) -> DomainResult<AlertRule> {
        self.alerts.get_rule(id).await
    }

    /// Concrete `health.*` subjects observed on the services of `ws`.
    pub async fn seen_health(&self, ws: WorkspaceId) -> DomainResult<Vec<String>> {
        catalog::seen_health_subjects(self.observations.as_ref(), self.resolver.as_ref(), ws).await
    }

    /// Whether `ws` may take a new rule `r`: the workspace exists
    /// (`Invalid`), has room (`Conflict`) and `r` passes [`Self::check`].
    pub async fn check_new(&self, ws: WorkspaceId, r: &RuleDraft) -> DomainResult<()> {
        // Any failure reads as a missing workspace, as the API always said.
        self.tenancy.get_workspace(ws).await.map_err(|_| invalid("no such workspace"))?;
        let max = self.max_per_workspace;

        if self.alerts.list_rules(Some(ws)).await?.len() >= max {
            return Err(DomainError::Conflict(format!(
                "this workspace has the most alert rules allowed ({max}); delete one or raise [alerts] max_rules_per_workspace"
            )));
        }

        self.check(ws, r).await
    }

    /// Checks a rule's fields; the scope's ids must be in the workspace.
    /// Every refusal is `Invalid` with the message the operator sees.
    pub async fn check(&self, ws: WorkspaceId, r: &RuleDraft) -> DomainResult<()> {
        let name = r.name.trim();
        if name.is_empty() || name.chars().count() > MAX_RULE_NAME || name.chars().any(char::is_control) {
            return Err(invalid(format!("the name is 1 to {MAX_RULE_NAME} characters, without control characters")));
        }

        if r.description.chars().count() > MAX_DESCRIPTION {
            return Err(invalid("the description is at most 2000 characters"));
        }

        if !valid_subject(&r.subject) {
            return Err(invalid("the subject is lowercase dotted segments of a-z, 0-9, _ and - (at most 128 bytes)"));
        }

        // A typo would never fire: the subject must be one Forge produces,
        // for this scope (D-118).
        catalog::check_subject(&r.subject, r.scope.kind())?;
        crate::describe_spec(&r.subject, &r.spec)?;

        self.check_scope_ids(ws, &r.scope).await
    }

    /// The ids a scope names must exist in the workspace.
    async fn check_scope_ids(&self, ws: WorkspaceId, scope: &RuleScope) -> DomainResult<()> {
        if scope.len() > MAX_SCOPE_IDS {
            return Err(invalid("at most 500 ids in a scope"));
        }

        let at = (ws, self.clock.now());
        check_scope_ids(self.installations.as_ref(), &self.certificates, at, scope).await?;

        if let RuleScope::Servers { ids } = scope {
            for id in ids {
                // Any failure reads as a missing node, as the API always said.
                let s = self.servers.get_server(*id).await.map_err(|_| invalid(format!("no node {id}")))?;
                if s.workspace_id != ws {
                    return Err(invalid(format!("no node {id}")));
                }
            }
        }
        if let RuleScope::Services { ids } = scope
            && ids.iter().any(|i| i.is_empty() || i.len() > 64)
        {
            return Err(invalid("service ids are 1 to 64 characters"));
        }

        Ok(())
    }

    /// Saves a new rule from a draft that passed [`Self::check_new`].
    pub async fn create(&self, ws: WorkspaceId, r: RuleDraft, by: Principal) -> DomainResult<AlertRule> {
        let now = self.clock.now();
        let rule = AlertRule {
            id: AlertRuleId::new(),
            workspace_id: ws,
            name: r.name.trim().to_owned(),
            description: r.description,
            enabled: r.enabled,
            severity: r.severity,
            scope: r.scope,
            subject: r.subject,
            spec: r.spec,
            revision: 1,
            created_by: by,
            created_at: now,
            updated_at: now,
        };
        self.alerts.create_rule(&rule).await?;

        Ok(rule)
    }

    /// Saves `old` changed to a draft that passed [`Self::check`], and
    /// whether evaluation starts again: only a change of what is evaluated
    /// starts a new revision; a new name or description keeps the timers.
    pub async fn update(&self, old: AlertRule, r: RuleDraft) -> DomainResult<(AlertRule, bool)> {
        let evaluated_changed =
            old.subject != r.subject || old.scope != r.scope || old.spec != r.spec || old.enabled != r.enabled;
        let revision = if evaluated_changed { old.revision + 1 } else { old.revision };
        let rule = AlertRule {
            name: r.name.trim().to_owned(),
            description: r.description,
            enabled: r.enabled,
            severity: r.severity,
            scope: r.scope,
            subject: r.subject,
            spec: r.spec,
            revision,
            updated_at: self.clock.now(),
            ..old
        };
        self.alerts.update_rule(&rule).await?;

        Ok((rule, evaluated_changed))
    }

    /// Deletes a rule. Its alarms stay as history.
    pub async fn delete(&self, id: AlertRuleId) -> DomainResult<()> {
        self.alerts.delete_rule(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjects_follow_the_observation_rule() {
        for ok in ["node.agent.status", "node.cpu.percent", "health.readiness.http-check", "a_b.c"] {
            assert!(valid_subject(ok), "{ok}");
        }

        for bad in ["", "Node.cpu", "a..b", ".a", "a.", "a b", "a/b", &"a".repeat(129)] {
            assert!(!valid_subject(bad), "{bad:?}");
        }
    }
}
