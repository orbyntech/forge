//! Which accounts a person may use on which nodes (D-333). Types and ports;
//! no I/O.
//!
//! `terminal.open` says that somebody may connect to a node. A login grant
//! narrows it to accounts, and it never gives access on its own.

use std::collections::BTreeSet;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::tags::valid_login;
use crate::{DomainError, DomainResult, EntityKind, EntityRef, GroupId, LoginGrantId, ServerId, Timestamp, UserId};

/// The most accounts, and the most commands, one grant lists.
pub const MAX_LISTED: usize = 50;
/// The longest command a grant lists.
pub const MAX_COMMAND: usize = 1_000;
/// The setting that says whether grants are enforced ([`GrantMode`]).
pub const MODE_SETTING: &str = "remote_access.login_grants";

/// Who a grant is for. A service account is a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Grantee {
    User(UserId),
    Group(GroupId),
}

/// Whether a missing grant stops a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantMode {
    /// Everybody with `terminal.open` connects as before; what a grant does
    /// not cover is listed for an administrator.
    Report,
    /// Without a grant the connection is refused.
    Enforce,
}

impl GrantMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            GrantMode::Report => "report",
            GrantMode::Enforce => "enforce",
        }
    }

    /// The mode a stored setting means. Only an update stores `report`, so
    /// anything else enforces.
    #[must_use]
    pub fn from_setting(value: Option<&str>) -> Self {
        if value == Some("report") { GrantMode::Report } else { GrantMode::Enforce }
    }
}

/// These accounts, on this scope, for this person or group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginGrant {
    pub id: LoginGrantId,
    pub grantee: Grantee,
    /// A workspace, cluster, environment or node.
    pub scope: EntityRef,
    pub accounts: Vec<String>,
    /// Also every other account the node reports, except privileged ones.
    pub any_account: bool,
    /// The account used when none is named.
    pub default_account: Option<String>,
    /// Only these exact commands, and no shell. Empty: no such limit.
    pub commands: Vec<String>,
    /// Tunnels to the node's SSH port, where Forge sees neither the account
    /// nor the commands.
    pub ssh_tunnel: bool,
    pub expires_at: Option<Timestamp>,
    pub created_by: String,
    pub created_at: Timestamp,
}

impl LoginGrant {
    #[must_use]
    pub fn expired(&self, now: Timestamp) -> bool {
        self.expires_at.is_some_and(|e| e <= now)
    }

    /// Checks what a person typed: the scope, the names and the limits.
    pub fn check(&self) -> DomainResult<()> {
        let invalid = |m: String| Err(DomainError::Invalid(m));

        if !matches!(
            self.scope.kind,
            EntityKind::Workspace | EntityKind::Cluster | EntityKind::Environment | EntityKind::Server
        ) {
            return invalid("a login grant is for a workspace, a cluster, an environment or a node".into());
        }

        if let Some(a) = self.accounts.iter().chain(&self.default_account).find(|a| !valid_login(a)) {
            return invalid(format!("`{}` is not a valid account name", a.escape_default()));
        }

        if self.accounts.len() > MAX_LISTED || self.commands.len() > MAX_LISTED {
            return invalid(format!("at most {MAX_LISTED} accounts and {MAX_LISTED} commands in one grant"));
        }

        if self.accounts.is_empty() && !self.any_account && !self.ssh_tunnel {
            return invalid("name at least one account".into());
        }

        if let Some(d) = &self.default_account
            && !self.any_account
            && !self.accounts.contains(d)
        {
            return invalid(format!("the default account `{d}` is not one of the granted accounts"));
        }

        if self.commands.iter().any(|c| c.trim().is_empty() || c.len() > MAX_COMMAND || c.contains('\0')) {
            return invalid(format!("a command is 1 to {MAX_COMMAND} characters"));
        }

        if self.ssh_tunnel && !self.commands.is_empty() {
            return invalid("a tunnel to the SSH port allows every command, so it cannot be limited to a list".into());
        }

        Ok(())
    }
}

/// An account that is root in practice, and why: a full `sudo` rule, or a
/// group such as `docker`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivilegedAccount {
    pub name: String,
    pub why: Vec<String>,
}

/// An account that can log in over SSH without Forge (D-338).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectLogin {
    pub name: String,
    /// Keys in its `authorized_keys` files.
    pub keys: u32,
    /// Whether it has a password that `sshd` accepts.
    pub password: bool,
}

/// The accounts a node reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeAccounts {
    /// Accounts somebody can log in with.
    pub logins: Vec<String>,
    /// Which of them are privileged; `None` when the node's agent does not
    /// say.
    pub privileged: Option<Vec<PrivilegedAccount>>,
}

impl NodeAccounts {
    /// Whether a wildcard covers `account`: the node reports it, and says
    /// that it is not privileged.
    #[must_use]
    pub fn ordinary(&self, account: &str) -> bool {
        account != "root"
            && self.logins.iter().any(|l| l == account)
            && self.privileged.as_ref().is_some_and(|p| p.iter().all(|x| x.name != account))
    }

    /// Whether `account` is root in practice, as far as the node says. An
    /// account the node says nothing about counts as privileged.
    #[must_use]
    pub fn privileged(&self, account: &str) -> bool {
        !self.ordinary(account)
    }
}

/// What a person wants to do with an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginUse<'a> {
    /// An interactive shell.
    Shell,
    /// One command, exactly as the node's shell gets it.
    Command(&'a str),
    /// The command is not known yet: whether the account is granted at all.
    Undecided,
    /// A tunnel to the node's SSH port.
    SshTunnel,
}

/// Why no grant allows it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginRefusal {
    /// No grant names the account.
    AccountNotGranted,
    /// A wildcard would cover it, but the account is privileged.
    PrivilegedAccount,
    /// A wildcard would cover it, but the node does not say which accounts
    /// are privileged.
    AccountUnknown,
    /// The grant lists commands, and this is not one of them.
    CommandNotListed,
    /// The grant lists commands, so it gives no shell.
    NoShell,
    /// No grant allows a tunnel to the SSH port.
    NoSshTunnel,
}

impl LoginRefusal {
    pub const ALL: [Self; 6] = [
        Self::AccountNotGranted,
        Self::PrivilegedAccount,
        Self::AccountUnknown,
        Self::CommandNotListed,
        Self::NoShell,
        Self::NoSshTunnel,
    ];

    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::AccountNotGranted => "account_not_granted",
            Self::PrivilegedAccount => "privileged_account",
            Self::AccountUnknown => "account_unknown",
            Self::CommandNotListed => "command_not_listed",
            Self::NoShell => "no_shell",
            Self::NoSshTunnel => "no_ssh_tunnel",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == s)
    }
}

/// What `grants` say about `account`. They are the person's own, still valid
/// and on the node. Returns the grant that allows it.
pub fn decide<'g>(
    grants: &'g [LoginGrant],
    node: &NodeAccounts,
    account: &str,
    want: LoginUse<'_>,
) -> Result<&'g LoginGrant, LoginRefusal> {
    if want == LoginUse::SshTunnel {
        return grants.iter().find(|g| g.ssh_tunnel).ok_or(LoginRefusal::NoSshTunnel);
    }

    let covers = |g: &LoginGrant| g.accounts.iter().any(|a| a == account) || (g.any_account && node.ordinary(account));
    let covering: Vec<&LoginGrant> = grants.iter().filter(|g| covers(g)).collect();

    if covering.is_empty() {
        let wildcard = grants.iter().any(|g| g.any_account);

        return Err(match &node.privileged {
            _ if !wildcard => LoginRefusal::AccountNotGranted,
            _ if account == "root" => LoginRefusal::PrivilegedAccount,
            None => LoginRefusal::AccountUnknown,
            Some(p) if p.iter().any(|x| x.name == account) => LoginRefusal::PrivilegedAccount,
            Some(_) => LoginRefusal::AccountUnknown,
        });
    }

    let allows = |g: &LoginGrant| match want {
        LoginUse::Undecided => true,
        LoginUse::Command(c) => g.commands.is_empty() || g.commands.iter().any(|x| x == c),
        LoginUse::Shell | LoginUse::SshTunnel => g.commands.is_empty(),
    };

    covering.into_iter().find(|g| allows(g)).ok_or(match want {
        LoginUse::Command(_) => LoginRefusal::CommandNotListed,
        _ => LoginRefusal::NoShell,
    })
}

/// The accounts `grants` give on a node: the named ones, and what a wildcard
/// covers there.
#[must_use]
pub fn accounts(grants: &[LoginGrant], node: &NodeAccounts) -> Vec<String> {
    let mut out: BTreeSet<&str> = grants.iter().flat_map(|g| &g.accounts).map(String::as_str).collect();

    if grants.iter().any(|g| g.any_account) {
        out.extend(node.logins.iter().map(String::as_str).filter(|l| node.ordinary(l)));
    }

    out.into_iter().map(str::to_owned).collect()
}

/// The account used when none is named: the default of the grant closest to
/// the node (`grants` come closest first), else the only account there is.
#[must_use]
pub fn default_account(grants: &[LoginGrant], node: &NodeAccounts) -> Option<String> {
    let usable = |a: &&String| decide(grants, node, a, LoginUse::Undecided).is_ok();

    if let Some(d) = grants.iter().filter_map(|g| g.default_account.as_ref()).find(usable) {
        return Some(d.clone());
    }

    match accounts(grants, node).as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    }
}

/// What the report-only mode let through and enforcement would refuse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginFinding {
    pub user_id: UserId,
    pub server_id: ServerId,
    pub account: String,
    pub reason: LoginRefusal,
    pub count: u64,
    pub first_at: Timestamp,
    pub last_at: Timestamp,
}

/// One connection that enforcement would refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmatched {
    pub user_id: UserId,
    pub server_id: ServerId,
    pub account: String,
    pub reason: LoginRefusal,
    pub at: Timestamp,
}

/// Stores login grants and what report-only mode found.
#[async_trait]
pub trait LoginGrantRepository: Send + Sync + std::fmt::Debug {
    /// Every grant, oldest first, expired ones too.
    async fn login_grants(&self) -> DomainResult<Vec<LoginGrant>>;
    /// The grants of `user` and of every group they are in.
    async fn login_grants_of(&self, user: UserId) -> DomainResult<Vec<LoginGrant>>;
    async fn get_login_grant(&self, id: LoginGrantId) -> DomainResult<Option<LoginGrant>>;
    async fn add_login_grant(&self, g: &LoginGrant) -> DomainResult<()>;
    async fn delete_login_grant(&self, id: LoginGrantId) -> DomainResult<bool>;

    /// Adds one to the finding of this person, node, account and reason.
    async fn add_login_finding(&self, u: &Unmatched) -> DomainResult<()>;
    /// The latest first.
    async fn login_findings(&self, limit: u32) -> DomainResult<Vec<LoginFinding>>;
    async fn clear_login_findings(&self) -> DomainResult<()>;
}

#[cfg(test)]
mod tests;
