//! Rules for crucial commands (D-336): kept per workspace, and asked before
//! a command, a shell or a container shell starts.

mod decide;
mod examples;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use forge_core::permissions::PermissionRepository;
use forge_core::ports::{ResourceResolver, TenancyRepository};
use forge_core::remote_rules::{Calendar, MOST_RULES, RemoteRule, RemoteRuleRepository, RuleMatch};
use forge_core::{
    Clock, DomainError, DomainResult, EntityKind, EntityRef, GroupId, RemoteRuleId, ResourceRef, ServerId, UserId,
    WorkspaceId,
};

pub use decide::{Attempt, Line, Matched, Place, Verdict, decide};
pub use examples::example_rules;

use crate::LoginPolicy;

/// The ports [`RulePolicy`] reads and writes.
#[derive(Debug)]
pub struct RulePorts {
    pub rules: Arc<dyn RemoteRuleRepository>,
    pub resolver: Arc<dyn ResourceResolver>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub groups: Arc<dyn PermissionRepository>,
    /// Says which accounts a node reports as root in practice.
    pub logins: Arc<LoginPolicy>,
    pub calendar: Arc<dyn Calendar>,
    pub clock: Arc<dyn Clock>,
}

/// What somebody wants to start on a node.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub user: UserId,
    pub workspace: WorkspaceId,
    pub server: ServerId,
    /// Empty in a container.
    pub account: &'a str,
    pub attempt: Attempt<'a>,
}

/// Keeps the rules and says what they mean for one attempt.
#[derive(Debug)]
pub struct RulePolicy {
    ports: RulePorts,
}

impl RulePolicy {
    #[must_use]
    pub fn new(ports: RulePorts) -> Self {
        Self { ports }
    }

    pub async fn list(&self, workspace: WorkspaceId) -> DomainResult<Vec<RemoteRule>> {
        self.ports.rules.remote_rules(workspace).await
    }

    pub async fn get(&self, id: RemoteRuleId) -> DomainResult<RemoteRule> {
        self.ports.rules.get_remote_rule(id).await?.ok_or_else(|| DomainError::NotFound("rule".into()))
    }

    /// Checks everything about a rule, so that none that cannot be read is
    /// ever stored: such a rule would stop every command.
    async fn check(&self, rule: &RemoteRule) -> DomainResult<()> {
        rule.check()?;

        if let RuleMatch::Program { arguments: Some(a), .. } = &rule.matches {
            decide::pattern(a)?;
        }

        if let Some(h) = &rule.hours {
            self.ports.calendar.covers(h, self.ports.clock.now())?;
        }

        let scope = self.ports.resolver.resolve(&rule.scope).await?;

        if !scope.is_within(&EntityRef::workspace(rule.workspace_id)) {
            return Err(DomainError::Invalid("the rule's scope is in another workspace".into()));
        }

        if let Some(g) = rule.approver_group
            && self.ports.groups.get_group(g).await?.is_none()
        {
            return Err(DomainError::Invalid("the group of approvers does not exist".into()));
        }

        Ok(())
    }

    /// Adds rules together, or none of them.
    pub async fn add(&self, workspace: WorkspaceId, rules: &[RemoteRule]) -> DomainResult<()> {
        for rule in rules {
            self.check(rule).await?;
        }

        if self.list(workspace).await?.len() + rules.len() > MOST_RULES {
            return Err(DomainError::Conflict(format!("a workspace has at most {MOST_RULES} rules")));
        }

        self.ports.rules.add_remote_rules(rules).await
    }

    /// Adds the example rules, switched off; those whose name exists already
    /// are left out.
    pub async fn add_examples(&self, workspace: WorkspaceId, by: &str) -> DomainResult<Vec<RemoteRule>> {
        let have = self.list(workspace).await?;
        let mut new = example_rules(workspace, by, self.ports.clock.now());
        new.retain(|n| have.iter().all(|h| h.name != n.name));
        self.add(workspace, &new).await?;

        Ok(new)
    }

    pub async fn save(&self, rule: &RemoteRule) -> DomainResult<()> {
        self.check(rule).await?;

        if self.ports.rules.save_remote_rule(rule).await? { Ok(()) } else { Err(DomainError::NotFound("rule".into())) }
    }

    pub async fn remove(&self, id: RemoteRuleId) -> DomainResult<()> {
        if self.ports.rules.remove_remote_rule(id).await? { Ok(()) } else { Err(DomainError::NotFound("rule".into())) }
    }

    /// The rules of any workspace that ask this group for approvals. Without
    /// the group nobody could approve what they hold.
    pub async fn asking(&self, group: GroupId) -> DomainResult<Vec<String>> {
        let mut out = Vec::new();

        for w in self.ports.tenancy.list_workspaces().await? {
            let rules = self.list(w.id).await?;
            out.extend(rules.into_iter().filter(|r| r.approver_group == Some(group)).map(|r| r.name));
        }

        Ok(out)
    }

    /// The environments of what runs on the node, and whether one of them is
    /// protected.
    pub async fn environments_of(
        &self,
        workspace: WorkspaceId,
        server: ServerId,
    ) -> DomainResult<(Vec<EntityRef>, bool)> {
        let node = self.ports.resolver.resolve(&EntityRef::server(server)).await?;
        let protected = self.protected(workspace, &node).await?;

        Ok((node.ancestors.into_iter().filter(|a| a.kind == EntityKind::Environment).collect(), protected))
    }

    /// Whether the node is in a protected environment.
    async fn protected(&self, workspace: WorkspaceId, node: &ResourceRef) -> DomainResult<bool> {
        let on: Vec<&EntityRef> = node.ancestors.iter().filter(|a| a.kind == EntityKind::Environment).collect();

        if on.is_empty() {
            return Ok(false);
        }

        let all = self.ports.tenancy.list_environments(workspace, None).await?;

        Ok(all.iter().any(|e| e.protected && on.iter().any(|o| o.id == e.id.to_string())))
    }

    /// The groups `user` is in.
    pub async fn groups_of(&self, user: UserId) -> DomainResult<Vec<GroupId>> {
        let all = self.ports.groups.list_memberships().await?;

        Ok(all.into_iter().filter(|(_, u)| *u == user).map(|(g, _)| g).collect())
    }

    /// What the rules say. On an error the caller must refuse: a rule that
    /// cannot be read may be the one that blocks.
    pub async fn judge(&self, asked: &Asked<'_>) -> DomainResult<Verdict> {
        let mut rules = self.list(asked.workspace).await?;
        rules.retain(|r| r.enabled);

        self.judge_by(&rules, asked).await
    }

    /// What the rules would say if all of them were switched on.
    pub async fn judge_by_all(&self, asked: &Asked<'_>) -> DomainResult<Verdict> {
        let mut rules = self.list(asked.workspace).await?;
        rules.iter_mut().for_each(|r| r.enabled = true);

        self.judge_by(&rules, asked).await
    }

    async fn judge_by(&self, rules: &[RemoteRule], asked: &Asked<'_>) -> DomainResult<Verdict> {
        if rules.is_empty() {
            return Ok(Verdict::free());
        }

        let node = self.ports.resolver.resolve(&EntityRef::server(asked.server)).await?;
        let place = Place {
            node: &node,
            protected: self.protected(asked.workspace, &node).await?,
            accounts: &self.ports.logins.accounts_of(asked.server).await?,
            user: asked.user,
            groups: &self.groups_of(asked.user).await?,
            account: asked.account,
            at: self.ports.clock.now(),
        };

        decide(rules, asked.attempt, &place, self.ports.calendar.as_ref())
    }
}
