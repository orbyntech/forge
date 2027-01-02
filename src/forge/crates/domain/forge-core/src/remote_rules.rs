//! Rules for crucial commands (D-336). Types and ports; `forge-remote-policy`
//! decides.
//!
//! A rule matches the text of a command. That guards against mistakes; it is
//! not a security boundary. What bounds a person is the account.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::access_windows::{AccessWindow, Day, TimeOfDay};
use crate::login_grants::Grantee;
use crate::tags::valid_login;
use crate::{DomainError, DomainResult, EntityKind, EntityRef, GroupId, RemoteRuleId, Timestamp, WorkspaceId};

/// The most names, accounts or people one rule lists.
pub const MOST_LISTED: usize = 50;
/// The most rules of a workspace.
pub const MOST_RULES: usize = 200;
/// The longest pattern for arguments, in bytes.
pub const LONGEST_PATTERN: usize = 500;
/// The longest command a rule names exactly, in bytes.
pub const LONGEST_COMMAND: usize = 4_000;
/// The most people a rule asks for.
pub const MOST_APPROVERS: u8 = 3;

/// What happens to a command, the least strict first. The strictest of all
/// matching rules counts, so their order never matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleResult {
    Allow,
    /// It runs once a reason is given.
    Reason,
    /// Other people decide.
    Approve,
    Block,
}

impl RuleResult {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Reason => "reason",
            Self::Approve => "approve",
            Self::Block => "block",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Allow, Self::Reason, Self::Approve, Self::Block].into_iter().find(|x| x.as_str() == s)
    }
}

/// The accounts a rule is about. The account `sudo` changes to counts too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "names", rename_all = "snake_case")]
pub enum RuleAccounts {
    Any,
    /// `root`, and those the node reports as root in practice.
    Privileged,
    Named(Vec<String>),
}

/// What a rule matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleMatch {
    /// Every command and every shell.
    Any,
    /// A command that no other rule names, or that cannot be understood.
    Unknown,
    /// Programs by name, with a regular expression for their arguments.
    Program {
        names: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arguments: Option<String>,
    },
    /// This command line and no other.
    Exact { command: String },
    /// A shell on the node.
    Shell,
    /// A shell or a command in a container.
    Container,
}

/// The hours in which a rule holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleHours {
    pub days: Vec<Day>,
    pub start: TimeOfDay,
    /// At or before `start`: on the next day.
    pub end: TimeOfDay,
    /// An IANA time zone.
    pub zone: String,
}

impl RuleHours {
    /// The same hours as a window, which `forge-authz` can read.
    #[must_use]
    pub fn window(&self, name: &str) -> AccessWindow {
        AccessWindow {
            name: name.to_owned(),
            days: self.days.clone(),
            start: self.start,
            end: self.end,
            zone: self.zone.clone(),
            first_day: None,
            last_day: None,
            finish_minutes: 0,
            reason_required: false,
            skip_approval: false,
        }
    }
}

/// Reads the calendar of a rule's hours.
pub trait Calendar: Send + Sync + std::fmt::Debug {
    /// Whether `hours` include `at`. An error for a zone or days that cannot
    /// be read.
    fn covers(&self, hours: &RuleHours, at: Timestamp) -> DomainResult<bool>;
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRule {
    pub id: RemoteRuleId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub enabled: bool,
    /// The workspace, or a cluster, environment or node in it.
    pub scope: EntityRef,
    /// Only on nodes of protected environments.
    pub protected_only: bool,
    /// Empty: everybody.
    pub who: Vec<Grantee>,
    pub accounts: RuleAccounts,
    pub hours: Option<RuleHours>,
    pub matches: RuleMatch,
    pub result: RuleResult,
    /// How many people must approve; 0 unless `result` is `approve`.
    pub approvers: u8,
    /// Only people of this group can approve.
    pub approver_group: Option<GroupId>,
    /// Whether the output of a command it matches is kept (D-337).
    pub keep_output: bool,
    pub created_by: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn invalid<T>(m: impl Into<String>) -> DomainResult<T> {
    Err(DomainError::Invalid(m.into()))
}

impl RemoteRule {
    /// Checks what a person typed. The pattern and the hours are checked by
    /// those who read them.
    pub fn check(&self) -> DomainResult<()> {
        let name = self.name.trim();

        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return invalid("rule name: 1 to 80 characters, no control characters");
        }

        if !matches!(
            self.scope.kind,
            EntityKind::Workspace | EntityKind::Cluster | EntityKind::Environment | EntityKind::Server
        ) {
            return invalid("a rule is for a workspace, a cluster, an environment or a node");
        }

        if self.who.len() > MOST_LISTED {
            return invalid(format!("at most {MOST_LISTED} people and groups in one rule"));
        }

        if let RuleAccounts::Named(names) = &self.accounts {
            if names.is_empty() || names.len() > MOST_LISTED {
                return invalid(format!("name 1 to {MOST_LISTED} accounts"));
            }

            if let Some(a) = names.iter().find(|a| !valid_login(a)) {
                return invalid(format!("`{}` is not a valid account name", a.escape_default()));
            }
        }

        self.matches.check()?;

        match (self.result, self.approvers) {
            (RuleResult::Approve, 1..=MOST_APPROVERS) => {}
            (RuleResult::Approve, _) => return invalid(format!("ask for 1 to {MOST_APPROVERS} approvers")),
            (_, 0) if self.approver_group.is_none() => {}
            _ => return invalid("only a rule with the result `approve` has approvers"),
        }

        // A launcher or a shell can run anything, so allowing it would allow
        // everything.
        if self.result == RuleResult::Allow && matches!(self.matches, RuleMatch::Unknown) {
            return invalid("a rule cannot allow commands that are not understood; without a rule they are allowed");
        }

        Ok(())
    }
}

impl RuleMatch {
    fn check(&self) -> DomainResult<()> {
        match self {
            Self::Any | Self::Unknown | Self::Shell | Self::Container => Ok(()),
            Self::Exact { command } => {
                if command.trim().is_empty() || command.len() > LONGEST_COMMAND || command.contains('\0') {
                    return invalid(format!("an exact command is 1 to {LONGEST_COMMAND} bytes"));
                }

                Ok(())
            }
            Self::Program { names, arguments } => {
                if names.is_empty() || names.len() > MOST_LISTED {
                    return invalid(format!("name 1 to {MOST_LISTED} programs"));
                }

                let plain = |n: &String| !n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_ascii_graphic());

                if let Some(n) = names.iter().find(|n| !plain(n) || n.contains('/')) {
                    return invalid(format!("`{}`: name a program without its folder", n.escape_default()));
                }

                if arguments.as_ref().is_some_and(|a| a.is_empty() || a.len() > LONGEST_PATTERN) {
                    return invalid(format!("a pattern for arguments is 1 to {LONGEST_PATTERN} bytes"));
                }

                Ok(())
            }
        }
    }
}

/// Stores the rules.
#[async_trait]
pub trait RemoteRuleRepository: Send + Sync + std::fmt::Debug {
    /// The rules of a workspace, the oldest first.
    async fn remote_rules(&self, workspace: WorkspaceId) -> DomainResult<Vec<RemoteRule>>;

    async fn get_remote_rule(&self, id: RemoteRuleId) -> DomainResult<Option<RemoteRule>>;

    /// Adds the rules together, or none of them.
    async fn add_remote_rules(&self, rules: &[RemoteRule]) -> DomainResult<()>;

    /// `false` when the rule is gone.
    async fn save_remote_rule(&self, rule: &RemoteRule) -> DomainResult<bool>;

    /// `false` when it was gone already.
    async fn remove_remote_rule(&self, id: RemoteRuleId) -> DomainResult<bool>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(matches: RuleMatch, result: RuleResult) -> RemoteRule {
        let ws = WorkspaceId::new();

        RemoteRule {
            id: RemoteRuleId::new(),
            workspace_id: ws,
            name: "a rule".into(),
            enabled: true,
            scope: EntityRef::workspace(ws),
            protected_only: false,
            who: Vec::new(),
            accounts: RuleAccounts::Any,
            hours: None,
            matches,
            result,
            approvers: u8::from(result == RuleResult::Approve),
            approver_group: None,
            keep_output: false,
            created_by: "user:x".into(),
            created_at: Timestamp(0),
            updated_at: Timestamp(0),
        }
    }

    fn program(names: &[&str]) -> RuleMatch {
        RuleMatch::Program { names: names.iter().map(|n| (*n).to_owned()).collect(), arguments: None }
    }

    #[test]
    fn the_strictest_result_is_the_largest() {
        let all = [RuleResult::Block, RuleResult::Allow, RuleResult::Approve, RuleResult::Reason];
        assert_eq!(all.into_iter().max(), Some(RuleResult::Block));
        assert!(RuleResult::Reason < RuleResult::Approve);
    }

    #[test]
    fn a_rule_that_says_nothing_or_too_much_is_refused() {
        assert!(rule(program(&["rm"]), RuleResult::Approve).check().is_ok());

        for bad in [
            rule(program(&[]), RuleResult::Block),
            rule(program(&["/bin/rm"]), RuleResult::Block),
            rule(program(&["r\u{43c}"]), RuleResult::Block),
            rule(RuleMatch::Exact { command: " ".into() }, RuleResult::Allow),
            rule(RuleMatch::Unknown, RuleResult::Allow),
            RemoteRule { approvers: 4, ..rule(RuleMatch::Any, RuleResult::Approve) },
            RemoteRule { approvers: 0, ..rule(RuleMatch::Any, RuleResult::Approve) },
            RemoteRule { approvers: 1, ..rule(RuleMatch::Any, RuleResult::Block) },
            RemoteRule { accounts: RuleAccounts::Named(vec![]), ..rule(RuleMatch::Any, RuleResult::Block) },
            RemoteRule { name: "a\nb".into(), ..rule(RuleMatch::Any, RuleResult::Block) },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }
}
