//! The condition of a terminal rule.

use forge_core::command_log::{TerminalCommand, TerminalSession};
use forge_core::{DomainError, DomainResult};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use super::{TERMINAL_OPEN, is_asked};

/// Most conditions in one rule.
const MAX_CONDITIONS: usize = 20;
/// Longest pattern, in characters.
const MAX_PATTERN: usize = 500;
/// Largest compiled pattern, in bytes.
const MAX_COMPILED: usize = 1 << 20;
/// Longest quiet time, in minutes: a day.
const MAX_QUIET: u32 = 1_440;

/// What a condition looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// The command line, secrets masked.
    Command,
    /// The account the command ran as.
    Account,
    /// Who opened the terminal.
    Person,
    /// The account they signed in to the node as.
    Login,
    Node,
    /// The container's environment; for a node, any that runs on it.
    Environment,
    /// The service or stack the container belongs to.
    Service,
    Container,
    /// `terminal`, `container` or `exec`.
    Kind,
}

impl Field {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Account => "account",
            Self::Person => "person",
            Self::Login => "login",
            Self::Node => "node",
            Self::Environment => "environment",
            Self::Service => "service",
            Self::Container => "container",
            Self::Kind => "kind",
        }
    }
}

/// How a condition compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Matches,
    NotMatches,
}

/// One condition: a field and a regular expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalCondition {
    pub field: Field,
    pub op: Op,
    pub pattern: String,
}

const fn default_quiet() -> u32 {
    15
}

/// The `spec` of a `terminal.open` or `terminal.command` rule. Every
/// condition must hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalRule {
    #[serde(default)]
    pub conditions: Vec<TerminalCondition>,
    /// Also look at what other commands start, not only at what is typed.
    #[serde(default)]
    pub include_started: bool,
    /// Put the command into the alarm and its messages. Off: they say who
    /// and where, and the command stays in the command log.
    #[serde(default)]
    pub show_command: bool,
    /// Minutes without a match until a command alarm resolves.
    #[serde(default = "default_quiet")]
    pub quiet_minutes: u32,
}

/// A rule ready to compare.
#[derive(Debug)]
pub(super) struct Compiled {
    conditions: Vec<(Field, Op, Regex)>,
    include_started: bool,
}

fn invalid(m: impl Into<String>) -> DomainError {
    DomainError::Invalid(m.into())
}

impl TerminalRule {
    /// Reads and checks the `spec` of a rule about `subject`.
    pub fn parse(subject: &str, spec: &serde_json::Value) -> DomainResult<Self> {
        let r: Self =
            serde_json::from_value(spec.clone()).map_err(|e| invalid(format!("invalid rule condition: {e}")))?;
        let of_command = |c: &TerminalCondition| matches!(c.field, Field::Command | Field::Account);

        if subject == TERMINAL_OPEN && r.conditions.iter().any(of_command) {
            return Err(invalid("a rule about opening a terminal cannot look at commands"));
        }

        if is_asked(subject) {
            return if r.conditions.is_empty() {
                Ok(r)
            } else {
                Err(invalid("a rule about approvals or break-glass has no conditions; choose nodes instead"))
            };
        }

        if subject != TERMINAL_OPEN && !r.conditions.iter().any(|c| c.field == Field::Command) {
            return Err(invalid("a rule about commands needs a condition on the command"));
        }

        if !(1..=MAX_QUIET).contains(&r.quiet_minutes) {
            return Err(invalid(format!("quiet_minutes must be 1 to {MAX_QUIET}")));
        }

        r.compile()?;

        Ok(r)
    }

    pub(super) fn compile(&self) -> DomainResult<Compiled> {
        if self.conditions.len() > MAX_CONDITIONS {
            return Err(invalid(format!("at most {MAX_CONDITIONS} conditions in a rule")));
        }

        let conditions = self
            .conditions
            .iter()
            .map(|c| {
                if c.pattern.is_empty() || c.pattern.chars().count() > MAX_PATTERN {
                    return Err(invalid(format!("a pattern is 1 to {MAX_PATTERN} characters")));
                }

                // This engine has no backtracking, so no pattern can hang it.
                let r = RegexBuilder::new(&c.pattern)
                    .size_limit(MAX_COMPILED)
                    .build()
                    .map_err(|e| invalid(format!("`{}` is not a valid regular expression: {e}", c.pattern)))?;

                Ok((c.field, c.op, r))
            })
            .collect::<DomainResult<_>>()?;

        Ok(Compiled { conditions, include_started: self.include_started })
    }

    /// The condition in words.
    #[must_use]
    pub fn describe(&self) -> String {
        let one = |c: &TerminalCondition| {
            let verb = if c.op == Op::Matches { "matches" } else { "does not match" };

            format!("{} {verb} /{}/", c.field.as_str(), c.pattern)
        };

        if self.conditions.is_empty() {
            return "any terminal".into();
        }

        self.conditions.iter().map(one).collect::<Vec<_>>().join(" and ")
    }
}

impl Compiled {
    pub(super) fn holds(&self, s: &TerminalSession, c: Option<&TerminalCommand>) -> bool {
        if c.is_some_and(|c| !c.typed && !self.include_started) {
            return false;
        }

        self.conditions.iter().all(|(field, op, r)| {
            let hit = values(*field, s, c).into_iter().any(|v| r.is_match(v));

            hit == (*op == Op::Matches)
        })
    }
}

fn values<'a>(f: Field, s: &'a TerminalSession, c: Option<&'a TerminalCommand>) -> Vec<&'a str> {
    let one = match f {
        Field::Command => c.map(|c| c.command.as_str()),
        Field::Account => c.map(|c| c.account.as_str()),
        Field::Person => Some(s.person.as_str()),
        Field::Login => Some(s.login.as_str()),
        Field::Node => Some(s.node.name.as_str()),
        Field::Service => s.service.as_ref().map(|x| x.name.as_str()),
        Field::Container => s.container.as_deref(),
        Field::Kind => Some(s.kind.as_str()),
        Field::Environment => return s.environments.iter().map(|e| e.name.as_str()).collect(),
    };

    one.into_iter().collect()
}

/// The commands a rule would have matched, for trying it out.
pub fn matching<'a>(
    rule: &TerminalRule,
    rows: &'a [forge_core::command_log::CommandRow],
) -> DomainResult<Vec<&'a forge_core::command_log::CommandRow>> {
    let r = rule.compile()?;

    Ok(rows.iter().filter(|x| r.holds(&x.session, Some(&x.command))).collect())
}
