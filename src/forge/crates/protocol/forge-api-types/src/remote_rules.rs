//! Rules for commands on nodes, approvals and break-glass (D-336).

use forge_core::DomainError;
use forge_core::access_windows::Day;
use forge_core::remote_rules::{RuleHours, RuleMatch};
use forge_core::terminal_recordings::RecordWhere;
use serde::{Deserialize, Serialize};

pub use crate::remote_access::Named;

/// The hours in which a rule holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Hours {
    /// `mon` to `sun`; default: every day.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub days: Vec<Day>,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`; at or before `start`: on the next day.
    pub end: String,
    /// An IANA time zone, such as `Europe/Amsterdam`.
    pub zone: String,
}

impl TryFrom<Hours> for RuleHours {
    type Error = DomainError;

    fn try_from(h: Hours) -> Result<Self, DomainError> {
        let time = |t: &str| t.parse().map_err(DomainError::Invalid);

        Ok(Self {
            days: if h.days.is_empty() { Day::ALL.to_vec() } else { h.days },
            start: time(&h.start)?,
            end: time(&h.end)?,
            zone: h.zone,
        })
    }
}

impl From<RuleHours> for Hours {
    fn from(h: RuleHours) -> Self {
        Self { days: h.days, start: h.start.to_string(), end: h.end.to_string(), zone: h.zone }
    }
}

/// What a rule matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Matches {
    /// Every command and every shell.
    Any,
    /// A command that no other rule names, or that cannot be understood,
    /// such as `sh -c …`.
    Unknown,
    /// Programs by name.
    Program {
        names: Vec<String>,
        /// A regular expression for the arguments. A rule that allows must
        /// match all of them; any other rule matches a part.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arguments: Option<String>,
    },
    /// This command line and no other.
    Exact { command: String },
    /// A shell on a node.
    Shell,
    /// A shell or a command in a container.
    Container,
}

impl From<Matches> for RuleMatch {
    fn from(m: Matches) -> Self {
        match m {
            Matches::Any => Self::Any,
            Matches::Unknown => Self::Unknown,
            Matches::Program { names, arguments } => Self::Program { names, arguments },
            Matches::Exact { command } => Self::Exact { command },
            Matches::Shell => Self::Shell,
            Matches::Container => Self::Container,
        }
    }
}

impl From<RuleMatch> for Matches {
    fn from(m: RuleMatch) -> Self {
        match m {
            RuleMatch::Any => Self::Any,
            RuleMatch::Unknown => Self::Unknown,
            RuleMatch::Program { names, arguments } => Self::Program { names, arguments },
            RuleMatch::Exact { command } => Self::Exact { command },
            RuleMatch::Shell => Self::Shell,
            RuleMatch::Container => Self::Container,
        }
    }
}

/// `POST /remote-access/rules` and `PUT /remote-access/rules/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewRule {
    pub name: String,
    /// Default: on.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// `<kind>:<id>`: workspace, cluster, environment or server. Default:
    /// the whole workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Only on nodes of protected environments.
    #[serde(default)]
    pub protected_only: bool,
    /// People and service accounts it is for: id, user name or e-mail.
    /// Without any and without `groups`: everybody.
    #[serde(default)]
    pub users: Vec<String>,
    /// Access groups it is for: id or name.
    #[serde(default)]
    pub groups: Vec<String>,
    /// Accounts on the node; the account `sudo` changes to counts too.
    /// Default: every account.
    #[serde(default)]
    pub accounts: Vec<String>,
    /// Only `root` and accounts that are root in practice.
    #[serde(default)]
    pub privileged_accounts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<Hours>,
    pub matches: Matches,
    /// `allow`, `reason`, `approve` or `block`.
    pub result: String,
    /// With `approve`: how many people must approve, 1 to 3. Default: 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approvers: Option<u8>,
    /// With `approve`: only people of this access group (id or name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approver_group: Option<String>,
    /// Keep the output of a command it matches, for replay.
    #[serde(default)]
    pub keep_output: bool,
}

const fn yes() -> bool {
    true
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub scope: Named,
    pub protected_only: bool,
    /// Empty: everybody.
    pub who: Vec<Named>,
    /// Empty: every account, or the privileged ones.
    pub accounts: Vec<String>,
    pub privileged_accounts: bool,
    pub hours: Option<Hours>,
    pub matches: Matches,
    pub result: String,
    pub approvers: u8,
    pub approver_group: Option<Named>,
    /// Whether the output of a command it matches is kept.
    #[serde(default)]
    pub keep_output: bool,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl From<&Rule> for NewRule {
    /// The body that saves the rule as it is.
    fn from(r: &Rule) -> Self {
        let of = |kind: &str| r.who.iter().filter(|w| w.kind == kind).map(|w| w.id.clone()).collect();

        Self {
            name: r.name.clone(),
            enabled: r.enabled,
            scope: Some(format!("{}:{}", r.scope.kind, r.scope.id)),
            protected_only: r.protected_only,
            users: of("user"),
            groups: of("group"),
            accounts: r.accounts.clone(),
            privileged_accounts: r.privileged_accounts,
            hours: r.hours.clone(),
            matches: r.matches.clone(),
            result: r.result.clone(),
            approvers: Some(r.approvers),
            approver_group: r.approver_group.as_ref().map(|g| g.id.clone()),
            keep_output: r.keep_output,
        }
    }
}

/// `POST /remote-access/rules/test`: what the rules say, without running
/// anything. Give one of `argv`, `command` and `shell`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TestRules {
    pub server_id: String,
    /// The account on the node.
    pub account: String,
    /// For whom; default: yourself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argv: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// A shell instead of a command.
    #[serde(default)]
    pub shell: bool,
    /// In a container instead of on the node.
    #[serde(default)]
    pub container: bool,
    /// As if every rule was switched on.
    #[serde(default)]
    pub all_rules: bool,
}

/// A rule that matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MatchedRule {
    pub id: String,
    pub name: String,
    pub result: String,
}

/// What the rules say about one command or shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Tested {
    /// The strictest result; `allow` when no rule matches.
    pub result: String,
    /// The strictest first.
    pub matched: Vec<MatchedRule>,
    /// How many people must approve.
    pub approvers: u8,
    pub reason_required: bool,
    /// Why the command is not understood, so that only an exact rule can
    /// allow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
    /// The programs that were found in it.
    pub programs: Vec<String>,
}

/// What one person decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Decided {
    pub by: Named,
    pub approve: bool,
    pub note: Option<String>,
    pub at: i64,
}

/// Approvals that one rule asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Needed {
    pub rule: String,
    pub approvers: u8,
    pub group: Option<Named>,
}

/// A request that other people decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Request {
    pub id: String,
    /// `command`, `shell`, `container` or `extension`.
    pub kind: String,
    /// `pending`, `approved`, `used`, `denied`, `cancelled` or `expired`.
    pub status: String,
    pub requester: Named,
    pub node: Option<Named>,
    /// The environments of what runs on the node.
    pub environments: Vec<Named>,
    /// Whether one of them is protected.
    pub protected: bool,
    pub account: String,
    pub container: Option<String>,
    /// The command, with secrets masked and characters that cannot be seen
    /// written out (`\u{202e}`).
    pub command: Option<String>,
    /// Whether the command holds characters that cannot be seen, or letters
    /// that look like others.
    pub unusual_characters: bool,
    pub command_sha256: Option<String>,
    pub stdin_bytes: u64,
    pub stdin_sha256: Option<String>,
    /// Whether the command gets a terminal, so that its input is typed
    /// later and cannot be approved.
    pub tty: bool,
    /// How long an approved shell may stay open, or an extension lasts.
    pub minutes: Option<u32>,
    pub reason: Option<String>,
    pub needs: Vec<Needed>,
    pub decisions: Vec<Decided>,
    /// Whether you can decide it now.
    pub yours: bool,
    /// Why you cannot, in words.
    pub not_yours: Option<String>,
    pub created_at: i64,
    /// When it ends without an answer; once approved, when it must be used.
    pub expires_at: i64,
    pub settled_at: Option<i64>,
    pub used_at: Option<i64>,
    /// The terminal session that used it.
    pub session: Option<String>,
}

/// `POST /remote-access/requests/{id}/approve` and `…/deny`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Decide {
    /// One line for the requester.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `POST /remote-access/extensions`: more time on a node after an access
/// window closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Extend {
    pub server_id: String,
    /// 1 to 240.
    pub minutes: u32,
    pub reason: String,
}

/// One use of break-glass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BreakGlass {
    /// The terminal session.
    pub session: String,
    pub user: Named,
    pub node: Named,
    pub account: String,
    pub kind: String,
    pub command: Option<String>,
    pub reason: String,
    pub at: i64,
    pub reviewed_by: Option<Named>,
    pub reviewed_at: Option<i64>,
    pub note: Option<String>,
}

/// `POST /remote-access/break-glass/{session}/review`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub note: String,
}

/// `GET` and `PUT /remote-access/approval-times`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ApprovalTimes {
    /// Minutes until a request nobody answered ends (1 to 1440).
    pub answer_minutes: u32,
    /// Minutes in which an approved request must be used (1 to 240).
    pub use_minutes: u32,
}

/// `PUT /remote-access/recordings` (D-337).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RecordingPolicy {
    /// Which shells are recorded: `nowhere`, `protected` (on nodes with
    /// something of a protected environment) or `everywhere`.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub record: RecordWhere,
    /// Days a recording is kept (1 to 365).
    pub keep_days: u32,
    /// Whether a session that cannot be recorded is refused or ended.
    /// Otherwise it goes on and an alarm says so.
    pub required: bool,
    /// The space all recordings may take, in GB (1 to 10000); the oldest
    /// are deleted to make room. Left out: as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gb: Option<u32>,
}

/// `GET /remote-access/recordings` (D-337), and the answer to a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RecordingSettings {
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub record: RecordWhere,
    pub keep_days: u32,
    pub required: bool,
    /// Absent: a server before 0.1.7, which has no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gb: Option<u32>,
    /// The space all recordings take, in bytes; absent when not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_bytes: Option<u64>,
}
