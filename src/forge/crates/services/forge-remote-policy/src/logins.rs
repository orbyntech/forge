//! Login grants: which accounts a person may use on a node (D-333).

use std::sync::Arc;

use forge_core::login_grants::{
    DirectLogin, GrantMode, Grantee, LoginGrant, LoginGrantRepository, LoginRefusal, LoginUse, MODE_SETTING,
    NodeAccounts, PrivilegedAccount, Unmatched, accounts, decide, default_account,
};
use forge_core::ports::{ResourceResolver, SettingsRepository};
use forge_core::tags::FactsRepository;
use forge_core::{Clock, DomainResult, EntityRef, LoginGrantId, ResourceRef, ServerId, UserId, WorkspaceId};
use serde::Serialize;
use serde_json::Value;

/// Somebody who wants to use an account on a node.
#[derive(Debug, Clone, Copy)]
pub struct Login<'a> {
    pub user: UserId,
    pub server: ServerId,
    pub account: &'a str,
    pub want: LoginUse<'a>,
}

/// Why a login is refused, and what would be allowed instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub account: String,
    pub reason: LoginRefusal,
    /// The accounts this person may use on the node.
    pub accounts: Vec<String>,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let a = &self.account;

        match self.reason {
            LoginRefusal::AccountNotGranted => write!(f, "you may not use the account `{a}` on this node")?,
            LoginRefusal::PrivilegedAccount => write!(
                f,
                "`{a}` has the rights of root on this node, so a login grant must name it; \"any account\" does not cover it"
            )?,
            LoginRefusal::AccountUnknown => write!(
                f,
                "this node does not report `{a}` as an ordinary account, so a login grant must name it (an older agent \
                 does not report this; update it)"
            )?,
            LoginRefusal::CommandNotListed => {
                return write!(
                    f,
                    "your login grant for `{a}` on this node lists the commands you may run, and this is not one of them"
                );
            }
            LoginRefusal::NoShell => {
                return write!(f, "your login grant for `{a}` on this node allows listed commands only, no shell");
            }
            LoginRefusal::NoSshTunnel => {
                return write!(f, "a tunnel to a node's SSH port needs a login grant that allows it");
            }
        }

        match self.accounts.as_slice() {
            [] => write!(f, ". You have no login grant here; ask an administrator for one"),
            list => write!(f, ". You may use: {}", list.join(", ")),
        }
    }
}

/// What a person may use on one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginAccess {
    pub accounts: Vec<String>,
    /// The account used when none is named.
    pub default_account: Option<String>,
    /// The only commands allowed, when every grant here lists commands.
    pub commands: Vec<String>,
    /// Whether an interactive shell is allowed.
    pub shell: bool,
    pub ssh_tunnel: bool,
}

/// The ports [`LoginPolicy`] reads and writes.
#[derive(Debug)]
pub struct LoginPorts {
    pub grants: Arc<dyn LoginGrantRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub resolver: Arc<dyn ResourceResolver>,
    pub facts: Arc<dyn FactsRepository>,
    pub clock: Arc<dyn Clock>,
}

/// Decides which accounts a person may use.
#[derive(Debug)]
pub struct LoginPolicy {
    ports: LoginPorts,
}

/// The accounts in a node's facts.
fn node_accounts(facts: Option<&Value>) -> NodeAccounts {
    let Some(facts) = facts else { return NodeAccounts::default() };
    let logins = facts
        .get("login_accounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();

    // Something else than this list means that the node does not say, and a
    // wildcard then covers nothing.
    let privileged =
        facts.get("privileged_accounts").and_then(|v| serde_json::from_value::<Vec<PrivilegedAccount>>(v.clone()).ok());

    NodeAccounts { logins, privileged }
}

/// How far `scope` is from the node: 0 is the node itself.
fn distance(node: &ResourceRef, scope: &EntityRef) -> usize {
    if node.entity == *scope {
        return 0;
    }

    node.ancestors.iter().position(|a| a == scope).map_or(usize::MAX, |i| i + 1)
}

impl LoginPolicy {
    #[must_use]
    pub fn new(ports: LoginPorts) -> Self {
        Self { ports }
    }

    /// Whether a missing grant stops a person.
    pub async fn mode(&self) -> DomainResult<GrantMode> {
        Ok(GrantMode::from_setting(self.ports.settings.get_setting(MODE_SETTING).await?.as_deref()))
    }

    /// Turns enforcement on or off. What was found so far goes when it
    /// starts: it no longer says what would happen.
    pub async fn set_mode(&self, mode: GrantMode) -> DomainResult<()> {
        self.ports.settings.put_setting(MODE_SETTING, mode.as_str(), self.ports.clock.now()).await?;

        if mode == GrantMode::Enforce {
            self.ports.grants.clear_login_findings().await?;
        }

        Ok(())
    }

    /// The accounts that can log in to each of `servers` without Forge.
    /// `None` where the node does not say.
    pub async fn direct_logins(&self, servers: &[ServerId]) -> DomainResult<Vec<Option<Vec<DirectLogin>>>> {
        let facts = self.ports.facts.all_facts().await?;
        let of = |s| facts.get(s)?.0.get("direct_logins").and_then(|v| serde_json::from_value(v.clone()).ok());

        Ok(servers.iter().map(of).collect())
    }

    /// The accounts `server` reports.
    pub async fn accounts_of(&self, server: ServerId) -> DomainResult<NodeAccounts> {
        let facts = self.ports.facts.facts_of(server).await?;

        Ok(node_accounts(facts.as_ref().map(|(f, _)| f)))
    }

    /// The person's valid grants on `server`, the closest scope first.
    async fn grants_on(&self, user: UserId, server: ServerId) -> DomainResult<Vec<LoginGrant>> {
        let grants = self.ports.grants.login_grants_of(user).await?;

        if grants.is_empty() {
            return Ok(grants);
        }

        let node = self.ports.resolver.resolve(&EntityRef::server(server)).await?;

        Ok(on_node(&grants, &node, self.ports.clock.now()))
    }

    /// Whether the login is granted. While grants only report, a login
    /// without one is noted and let through (`Ok(Ok(None))`).
    pub async fn check(&self, login: &Login<'_>) -> DomainResult<Result<Option<LoginGrantId>, Refused>> {
        let refused = match self.look(login).await? {
            Ok(grant) => return Ok(Ok(Some(grant))),
            Err(r) => r,
        };

        if self.mode().await? == GrantMode::Enforce {
            return Ok(Err(refused));
        }

        let noted = self
            .ports
            .grants
            .add_login_finding(&Unmatched {
                user_id: login.user,
                server_id: login.server,
                account: login.account.to_owned(),
                reason: refused.reason,
                at: self.ports.clock.now(),
            })
            .await;

        // Reporting must not stop anybody.
        if let Err(e) = noted {
            tracing::warn!(error = %e, "a login without a grant could not be noted");
        }

        Ok(Ok(None))
    }

    /// [`Self::check`] for a session that is open already: notes nothing,
    /// and an error ends it.
    pub async fn still(&self, login: &Login<'_>) -> bool {
        let checked = async {
            Ok::<_, forge_core::DomainError>(self.look(login).await?.is_ok() || self.mode().await? == GrantMode::Report)
        };

        match checked.await {
            Ok(ok) => ok,
            Err(e) => {
                tracing::warn!(error = %e, "a session ends: its login grant could not be checked");
                false
            }
        }
    }

    /// The grant the first administrator starts with, so that a new
    /// installation, where grants are enforced, locks nobody out: every
    /// account of the workspace that is not privileged, and `root`.
    pub async fn grant_starter(&self, user: UserId, workspace: WorkspaceId, by: &str) -> DomainResult<LoginGrant> {
        let grant = LoginGrant {
            any_account: true,
            ssh_tunnel: true,
            ..self.plain_grant(user, EntityRef::workspace(workspace), "root", by)
        };
        self.ports.grants.add_login_grant(&grant).await?;

        Ok(grant)
    }

    /// Grants an account that `user` just made on `server` to them, unless
    /// they may use it already.
    pub async fn grant_created(
        &self,
        user: UserId,
        server: ServerId,
        account: &str,
        by: &str,
    ) -> DomainResult<Option<LoginGrant>> {
        if self.look(&Login { user, server, account, want: LoginUse::Shell }).await?.is_ok() {
            return Ok(None);
        }

        let grant = self.plain_grant(user, EntityRef::server(server), account, by);
        self.ports.grants.add_login_grant(&grant).await?;

        Ok(Some(grant))
    }

    /// One account on one scope, without limits.
    fn plain_grant(&self, user: UserId, scope: EntityRef, account: &str, by: &str) -> LoginGrant {
        LoginGrant {
            id: LoginGrantId::new(),
            grantee: Grantee::User(user),
            scope,
            accounts: vec![account.to_owned()],
            any_account: false,
            default_account: None,
            commands: Vec::new(),
            ssh_tunnel: false,
            expires_at: None,
            created_by: by.to_owned(),
            created_at: self.ports.clock.now(),
        }
    }

    async fn look(&self, login: &Login<'_>) -> DomainResult<Result<LoginGrantId, Refused>> {
        let grants = self.grants_on(login.user, login.server).await?;
        let node = self.accounts_of(login.server).await?;

        Ok(decide(&grants, &node, login.account, login.want).map(|g| g.id).map_err(|reason| Refused {
            account: login.account.to_owned(),
            reason,
            accounts: accounts(&grants, &node),
        }))
    }

    /// What `user` may use on each of `servers`, in their order.
    pub async fn access(&self, user: UserId, servers: &[ServerId]) -> DomainResult<Vec<LoginAccess>> {
        let grants = self.ports.grants.login_grants_of(user).await?;
        let refs: Vec<EntityRef> = servers.iter().map(|s| EntityRef::server(*s)).collect();
        let nodes = self.ports.resolver.resolve_many(&refs).await;
        let facts = self.ports.facts.all_facts().await?;
        let now = self.ports.clock.now();
        let mut out = Vec::with_capacity(servers.len());

        for (server, node) in servers.iter().zip(nodes) {
            let on = on_node(&grants, &node?, now);
            let reported = node_accounts(facts.get(server).map(|(f, _)| f));
            let free = on.iter().any(|g| g.commands.is_empty() && (g.any_account || !g.accounts.is_empty()));
            let mut commands: Vec<String> =
                if free { Vec::new() } else { on.iter().flat_map(|g| g.commands.clone()).collect() };
            commands.sort();
            commands.dedup();

            out.push(LoginAccess {
                accounts: accounts(&on, &reported),
                default_account: default_account(&on, &reported),
                commands,
                shell: free,
                ssh_tunnel: on.iter().any(|g| g.ssh_tunnel),
            });
        }

        Ok(out)
    }

    /// The grants and findings themselves.
    #[must_use]
    pub fn repository(&self) -> &dyn LoginGrantRepository {
        self.ports.grants.as_ref()
    }
}

/// Those of `grants` that hold on `node` now, the closest scope first.
fn on_node(grants: &[LoginGrant], node: &ResourceRef, now: forge_core::Timestamp) -> Vec<LoginGrant> {
    let mut on: Vec<LoginGrant> =
        grants.iter().filter(|g| !g.expired(now) && node.is_within(&g.scope)).cloned().collect();
    on.sort_by_key(|g| distance(node, &g.scope));

    on
}
