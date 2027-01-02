//! Controlled access to nodes: login grants (D-333).

use serde::{Deserialize, Serialize};

/// A person, group or place with its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Named {
    /// `user`, `group`, `workspace`, `cluster`, `environment` or `server`.
    pub kind: String,
    pub id: String,
    pub name: String,
}

/// `POST /remote-access/login-grants`: these accounts, on this scope, for
/// one person, service account or group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewLoginGrant {
    /// A person or service account: id, user name or e-mail. Exactly one of
    /// `user` and `group`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// An access group: id or name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// `<kind>:<id>`: workspace, cluster, environment or server.
    pub scope: String,
    #[serde(default)]
    pub accounts: Vec<String>,
    /// Also every other account the node reports, except privileged ones
    /// (`root`, a full `sudo` rule, the `docker` group and the like).
    #[serde(default)]
    pub any_account: bool,
    /// The account used when none is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_account: Option<String>,
    /// Only these exact commands, and no shell. Empty: no such limit.
    #[serde(default)]
    pub commands: Vec<String>,
    /// Tunnels to the node's SSH port.
    #[serde(default)]
    pub ssh_tunnel: bool,
    /// Minutes until it ends (1 to 525 600); default: it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_in_minutes: Option<u32>,
}

/// One login grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LoginGrant {
    pub id: String,
    pub grantee: Named,
    pub scope: Named,
    pub accounts: Vec<String>,
    pub any_account: bool,
    pub default_account: Option<String>,
    pub commands: Vec<String>,
    pub ssh_tunnel: bool,
    pub expires_at: Option<i64>,
    pub expired: bool,
    pub created_by: String,
    pub created_at: i64,
}

/// What enforcement would refuse, counted while grants only report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LoginFinding {
    pub user: Named,
    pub node: Named,
    pub account: String,
    /// `account_not_granted`, `privileged_account`, `account_unknown`,
    /// `command_not_listed`, `no_shell` or `no_ssh_tunnel`.
    pub reason: String,
    pub count: u64,
    pub first_at: i64,
    pub last_at: i64,
}

/// `GET /remote-access/login-policy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LoginPolicy {
    /// `report` or `enforce`.
    pub mode: String,
    /// The latest first, at most 500.
    pub findings: Vec<LoginFinding>,
}

/// `PUT /remote-access/login-policy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SetLoginPolicy {
    /// `report` or `enforce`.
    pub mode: String,
}

/// `GET /remote-access/direct-logins`: who can log in to a node without
/// Forge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DirectLogins {
    pub node: Named,
    /// `None` when the node does not say: it is not Linux, or its agent is
    /// older.
    pub accounts: Option<Vec<DirectLoginAccount>>,
}

/// An account that can log in without Forge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DirectLoginAccount {
    pub name: String,
    /// Keys in its `authorized_keys` files.
    pub keys: u32,
    /// Whether it can log in with a password.
    pub password: bool,
}

/// What a person may use on one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NodeAccess {
    pub node: Named,
    pub accounts: Vec<String>,
    pub default_account: Option<String>,
    /// The only commands allowed, when there is such a limit.
    pub commands: Vec<String>,
    /// Whether an interactive shell is allowed.
    pub shell: bool,
    pub ssh_tunnel: bool,
    /// When the access ends by itself: an expiry, or a window that closes
    /// (epoch ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
    /// Set while there is no access: the window that would give it and when
    /// it opens, in words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<String>,
}

/// `GET /remote-access/access`: the nodes a person may connect to, now or
/// when an access window opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AccessReport {
    pub user: Named,
    /// While `false`, every account works and `accounts` says what will be
    /// left once grants are enforced.
    pub enforced: bool,
    pub nodes: Vec<NodeAccess>,
}
