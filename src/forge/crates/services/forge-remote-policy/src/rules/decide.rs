//! What the rules say about one attempt (D-336).

use forge_core::login_grants::{Grantee, NodeAccounts};
use forge_core::remote_requests::Need;
use forge_core::remote_rules::{Calendar, RemoteRule, RuleAccounts, RuleMatch, RuleResult};
use forge_core::{DomainError, DomainResult, EntityRef, GroupId, RemoteRuleId, ResourceRef, Timestamp, UserId};
use regex::{Regex, RegexBuilder};

use crate::commands::{Analysis, Part};

/// The most memory one compiled pattern takes, in bytes.
const PATTERN_SIZE: usize = 1 << 20;

/// A command line and what is known about it.
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    /// The line as the node's shell gets it.
    pub text: &'a str,
    pub analysis: &'a Analysis,
}

/// What somebody wants to start.
#[derive(Debug, Clone, Copy)]
pub enum Attempt<'a> {
    Command(Line<'a>),
    /// A shell on the node.
    Shell,
    /// A shell in a container, or a command there.
    Container(Option<Line<'a>>),
}

/// Who wants it, where and when.
#[derive(Debug)]
pub struct Place<'a> {
    pub node: &'a ResourceRef,
    /// The environments of the node and of what runs on it.
    pub environments: &'a [ResourceRef],
    /// Whether one of them is protected.
    pub protected: bool,
    pub accounts: &'a NodeAccounts,
    pub user: UserId,
    pub groups: &'a [GroupId],
    /// Empty in a container.
    pub account: &'a str,
    pub at: Timestamp,
}

/// A rule that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched {
    pub id: RemoteRuleId,
    pub name: String,
    pub result: RuleResult,
}

/// What the rules say together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The strictest result.
    pub result: RuleResult,
    /// Every rule that matched, the strictest first.
    pub matched: Vec<Matched>,
    /// The approvals it needs.
    pub needs: Vec<Need>,
    /// Whether a rule asks for a reason.
    pub reason: bool,
    /// Whether a rule keeps the output of a command.
    pub keep_output: bool,
    /// Why the command is not understood.
    pub unknown: Option<&'static str>,
}

impl Verdict {
    /// What holds without any rule.
    #[must_use]
    pub const fn free() -> Self {
        Self {
            result: RuleResult::Allow,
            matched: Vec::new(),
            needs: Vec::new(),
            reason: false,
            keep_output: false,
            unknown: None,
        }
    }

    /// The names of the rules with the strictest result.
    #[must_use]
    pub fn because(&self) -> String {
        let names: Vec<String> =
            self.matched.iter().filter(|m| m.result == self.result).map(|m| format!("\"{}\"", m.name)).collect();

        names.join(", ")
    }
}

impl Place<'_> {
    /// Whether `scope` holds the node, or something that runs on it.
    fn touches(&self, scope: &EntityRef) -> bool {
        self.node.is_within(scope) || self.environments.iter().any(|e| e.is_within(scope))
    }

    /// Whether `scope` holds the node, or everything that runs on it.
    fn covered_by(&self, scope: &EntityRef) -> bool {
        self.node.is_within(scope)
            || (!self.environments.is_empty() && self.environments.iter().all(|e| e.is_within(scope)))
    }
}

/// Compiles a rule's pattern for arguments.
pub(super) fn pattern(text: &str) -> DomainResult<Regex> {
    RegexBuilder::new(text)
        .size_limit(PATTERN_SIZE)
        .build()
        .map_err(|e| DomainError::Invalid(format!("the pattern for arguments cannot be read: {e}")))
}

/// Whether `rule` is about these accounts.
fn about(rule: &RemoteRule, account: &str, place: &Place<'_>) -> bool {
    match &rule.accounts {
        RuleAccounts::Any => true,
        // In a container there is no account of the node.
        _ if account.is_empty() => false,
        RuleAccounts::Privileged => place.accounts.privileged(account),
        RuleAccounts::Named(names) => names.iter().any(|n| n == account),
    }
}

/// The accounts an attempt uses: the login, and those `sudo` changes to.
fn accounts<'a>(place: &Place<'a>, line: Option<Line<'a>>) -> Vec<&'a str> {
    let changed = line.into_iter().flat_map(|l| l.analysis.parts.iter().filter_map(|p| p.account.as_deref()));

    std::iter::once(place.account).chain(changed).collect()
}

/// Whether the rule holds here, for this person, now.
fn holds(rule: &RemoteRule, place: &Place<'_>, calendar: &dyn Calendar) -> DomainResult<bool> {
    let theirs = |g: &Grantee| match g {
        Grantee::User(u) => *u == place.user,
        Grantee::Group(g) => place.groups.contains(g),
    };

    if !rule.enabled
        || (rule.protected_only && !place.protected)
        || !(rule.who.is_empty() || rule.who.iter().any(theirs))
        || !place.touches(&rule.scope)
    {
        return Ok(false);
    }

    rule.hours.as_ref().map_or(Ok(true), |h| calendar.covers(h, place.at))
}

/// Which programs of the line a `program` rule names.
fn named(
    rule: &RemoteRule,
    (names, arguments): (&[String], Option<&String>),
    line: Line<'_>,
    place: &Place<'_>,
) -> DomainResult<Vec<usize>> {
    let allow = rule.result == RuleResult::Allow;

    // Allowing needs certainty; a strict rule also counts for what is only
    // seen inside a launcher.
    if allow && !line.analysis.certain() {
        return Ok(Vec::new());
    }

    let arguments = arguments.map(|a| if allow { pattern(&format!("^(?:{a})$")) } else { pattern(a) }).transpose()?;
    let is = |p: &Part| {
        names.contains(&p.program)
            && arguments.as_ref().is_none_or(|a| a.is_match(&p.arguments()))
            && about(rule, p.account.as_deref().unwrap_or(place.account), place)
    };

    Ok(line.analysis.parts.iter().enumerate().filter(|(_, p)| is(p)).map(|(i, _)| i).collect())
}

/// What `rules` say about `attempt`. An error for a rule that cannot be
/// read: the caller must then refuse.
pub fn decide(
    rules: &[RemoteRule],
    attempt: Attempt<'_>,
    place: &Place<'_>,
    calendar: &dyn Calendar,
) -> DomainResult<Verdict> {
    let line = match attempt {
        Attempt::Command(l) => Some(l),
        Attempt::Container(l) => l,
        Attempt::Shell => None,
    };

    let used = accounts(place, line);
    let mut matched: Vec<&RemoteRule> = Vec::new();
    let mut unknowns: Vec<&RemoteRule> = Vec::new();

    // The programs that some rule names; all of them for an exact command.
    let mut known = vec![false; line.map_or(0, |l| l.analysis.parts.len())];
    let mut exact = false;

    for rule in rules {
        if !holds(rule, place, calendar)? {
            continue;
        }

        let concerns = used.iter().any(|a| about(rule, a, place));

        // What a rule allows for one environment does not vouch for a command
        // that reaches the others on the same node.
        let vouches = rule.result != RuleResult::Allow || place.covered_by(&rule.scope);

        match (&rule.matches, line) {
            (RuleMatch::Any, _) if concerns => matched.push(rule),
            (RuleMatch::Shell, _) if concerns && matches!(attempt, Attempt::Shell) => matched.push(rule),
            (RuleMatch::Container, _) if concerns && matches!(attempt, Attempt::Container(_)) => matched.push(rule),
            (RuleMatch::Exact { command }, Some(l)) if concerns && command.trim() == l.text.trim() => {
                exact |= vouches;
                matched.push(rule);
            }
            (RuleMatch::Program { names, arguments }, Some(l)) => {
                let parts = named(rule, (names, arguments.as_ref()), l, place)?;

                if !parts.is_empty() {
                    parts.into_iter().for_each(|i| known[i] |= vouches);
                    matched.push(rule);
                }
            }
            (RuleMatch::Unknown, Some(_)) => unknowns.push(rule),
            _ => {}
        }
    }

    if let Some(l) = line
        && !exact
    {
        let certain = l.analysis.certain();

        // The accounts of what no rule names; every account when the
        // command is not understood.
        let left: Vec<&str> = if certain {
            let unnamed = l.analysis.parts.iter().zip(&known).filter(|(_, k)| !**k);
            unnamed.map(|(p, _)| p.account.as_deref().unwrap_or(place.account)).collect()
        } else {
            used
        };

        matched.extend(unknowns.into_iter().filter(|r| left.iter().any(|a| about(r, a, place))));
    }

    Ok(verdict(&matched, line.and_then(|l| l.analysis.unknown)))
}

fn verdict(rules: &[&RemoteRule], unknown: Option<&'static str>) -> Verdict {
    let mut matched: Vec<Matched> =
        rules.iter().map(|r| Matched { id: r.id, name: r.name.clone(), result: r.result }).collect();
    matched.sort_by_key(|m| std::cmp::Reverse(m.result));

    let needs = rules
        .iter()
        .filter(|r| r.result == RuleResult::Approve)
        .map(|r| Need { rule: r.name.clone(), approvers: r.approvers, group: r.approver_group })
        .collect();

    Verdict {
        result: matched.first().map_or(RuleResult::Allow, |m| m.result),
        reason: rules.iter().any(|r| r.result == RuleResult::Reason),
        keep_output: rules.iter().any(|r| r.keep_output),
        matched,
        needs,
        unknown,
    }
}
