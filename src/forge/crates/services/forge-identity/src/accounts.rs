//! Accounts as an administrator manages them: the account list with each
//! account's last activity and kind (person or service account), disabling
//! and enabling an account, and deleting one (`/api/v1/users`). Nobody may
//! disable or delete their own account or the last enabled platform
//! administrator.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use forge_core::model::{RoleBinding, User};
use forge_core::permissions::{AccessPolicy, PermissionRepository, PrincipalLiveness};
use forge_core::ports::{ApiKeyRepository, RoleBindingRepository, SessionRepository, UserRepository};
use forge_core::{DomainError, DomainResult, Role, Timestamp, UserId};
use serde::Serialize;

/// What kind of account a row is, and so how it signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// A person: password, passkey or single sign-on.
    Person,
    /// A service account: API tokens only, never an interactive sign-in.
    Service,
}

/// A row of the account list.
#[derive(Debug, Clone, Serialize)]
pub struct UserRow {
    #[serde(flatten)]
    pub user: User,
    /// Last authenticated request (session or API key), epoch ms; `None`
    /// before the first.
    pub last_active: Option<Timestamp>,
    /// Person or service account.
    pub kind: AccountKind,
}

/// The account list rows: each user with its last activity, marked as a
/// service account when its id is in `services`.
fn account_rows(users: Vec<User>, active: &HashMap<UserId, Timestamp>, services: &HashSet<UserId>) -> Vec<UserRow> {
    users
        .into_iter()
        .map(|u| UserRow {
            last_active: active.get(&u.id).copied(),
            kind: if services.contains(&u.id) { AccountKind::Service } else { AccountKind::Person },
            user: u,
        })
        .collect()
}

/// The account whose username is `login`, or whose email it is when it
/// contains `@`. Surrounding spaces are ignored; the store compares without
/// regard to case.
pub async fn find_by_login(users: &dyn UserRepository, login: &str) -> DomainResult<Option<User>> {
    let login = login.trim();

    if login.contains('@') {
        return users.find_user_by_email(login).await;
    }

    users.find_user_by_username(login).await
}

/// The id of the user a request names by `id` or by `login` (exactly one
/// of them), or `None` when the login matches nobody. An id is not looked
/// up.
pub async fn named_user(
    users: &dyn UserRepository,
    id: Option<UserId>,
    login: Option<&str>,
) -> DomainResult<Option<UserId>> {
    match (id, login) {
        (Some(id), None) => Ok(Some(id)),
        (None, Some(login)) => Ok(find_by_login(users, login).await?.map(|u| u.id)),
        _ => Err(DomainError::Invalid("name the user by user_id or by login, one of them".into())),
    }
}

/// Why an administrator may not disable or delete an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountBlock {
    /// The account is the administrator's own.
    Yourself,
    /// The account is the only enabled platform administrator.
    LastAdmin,
}

impl AccountBlock {
    /// The refusal as the caller is told it (and as it is audited).
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Yourself => "you cannot disable or delete your own account; another administrator must do it",
            Self::LastAdmin => {
                "this is the only enabled platform administrator; grant platform admin to another user first"
            }
        }
    }
}

/// Why `caller` may not disable or delete `target`, given the ids of the
/// enabled platform administrators.
#[must_use]
pub fn account_block(caller: UserId, target: UserId, enabled_admins: &BTreeSet<UserId>) -> Option<AccountBlock> {
    if caller == target {
        Some(AccountBlock::Yourself)
    } else if enabled_admins.contains(&target) && enabled_admins.len() == 1 {
        Some(AccountBlock::LastAdmin)
    } else {
        None
    }
}

/// The account use cases, over the ports they need.
#[derive(Debug, Clone)]
pub struct UserAccounts {
    pub users: Arc<dyn UserRepository>,
    pub bindings: Arc<dyn RoleBindingRepository>,
    pub api_keys: Arc<dyn ApiKeyRepository>,
    pub sessions: Arc<dyn SessionRepository>,
    /// Which users are service accounts (the account list marks them).
    pub service_accounts: Arc<dyn PermissionRepository>,
    /// The policy engine's disabled-user set, kept in step with the flag
    /// (D-284): a disabled or deleted person is denied every action.
    pub liveness: Arc<dyn PrincipalLiveness>,
    /// The policy engine's access profile links, dropped with a deleted
    /// service account.
    pub access: Arc<dyn AccessPolicy>,
}

/// What a deleted service account held.
#[derive(Debug)]
pub struct DeletedServiceAccount {
    /// Its `svc-<name>`.
    pub name: String,
    /// Its role bindings, which the caller unlinks from the policy.
    pub bindings: Vec<RoleBinding>,
    /// How many access profile assignments it had.
    pub assignments: usize,
    /// How many tokens it had.
    pub tokens: usize,
}

/// A disable that failed part-way. When `disabled` is true the account was
/// already disabled (flag and policy) and only ending its sessions or API
/// keys failed: the caller still records the disable.
#[derive(Debug)]
pub struct DisableFailure {
    pub disabled: bool,
    pub error: DomainError,
}

/// Loads the disabled users and the owner of each service account into the
/// policy engine (start-up, D-284).
pub async fn load_liveness(
    users: &dyn UserRepository,
    accounts: &dyn PermissionRepository,
    liveness: &dyn PrincipalLiveness,
) -> DomainResult<()> {
    let disabled: Vec<UserId> = users.list_users().await?.into_iter().filter(|u| u.disabled).map(|u| u.id).collect();
    let owners: Vec<(UserId, UserId)> =
        accounts.list_service_accounts().await?.into_iter().map(|sa| (sa.user_id, sa.owner_id)).collect();
    liveness.load_liveness(&disabled, &owners);

    Ok(())
}

impl UserAccounts {
    /// Every account, with when it was last active and whether it is a
    /// service account.
    pub async fn list(&self) -> DomainResult<Vec<UserRow>> {
        let users = self.users.list_users().await?;
        let active = self.users.last_active().await?;
        let services: HashSet<UserId> =
            self.service_accounts.list_service_accounts().await?.into_iter().map(|sa| sa.user_id).collect();

        Ok(account_rows(users, &active, &services))
    }

    /// One account; `NotFound` when there is none.
    pub async fn get(&self, id: UserId) -> DomainResult<User> {
        self.users.get_user(id).await
    }

    /// Why `caller` may not disable or delete `target`; `None` when they may.
    pub async fn removal_block(&self, caller: UserId, target: UserId) -> DomainResult<Option<AccountBlock>> {
        let admin_ids: Vec<UserId> = self
            .bindings
            .list_bindings()
            .await?
            .into_iter()
            .filter(|b| b.role == Role::PlatformAdmin)
            .map(|b| b.user_id)
            .collect();
        let admins: BTreeSet<UserId> =
            self.users.get_users(&admin_ids).await?.into_iter().filter(|u| !u.disabled).map(|u| u.id).collect();

        Ok(account_block(caller, target, &admins))
    }

    /// Disables a person, denies them every action from now on (D-284) and
    /// ends their sessions and API keys. Not atomic: each step is safe to
    /// repeat, and the disabled flag alone already refuses the sessions and
    /// keys on their next request; a failure after the flag is reported
    /// with `disabled: true`. The caller ends the connections that stay
    /// open (terminals, event streams), their jobs and file grants.
    pub async fn disable(&self, id: UserId) -> Result<(), DisableFailure> {
        self.set_disabled(id, true).await.map_err(|error| DisableFailure { disabled: false, error })?;
        self.liveness.deactivate(id);

        let ended = async {
            self.sessions.delete_user_sessions(id).await?;
            self.api_keys.delete_user_api_keys(id).await?;

            Ok(())
        };

        ended.await.map_err(|error| DisableFailure { disabled: true, error })
    }

    /// Enables a disabled person again.
    pub async fn enable(&self, id: UserId) -> DomainResult<()> {
        self.set_disabled(id, false).await?;
        self.liveness.reactivate(id);

        Ok(())
    }

    /// Deletes a person account and what only it holds, in one transaction,
    /// and returns the role bindings it had, which the caller unlinks from
    /// the in-memory policy.
    pub async fn delete(&self, id: UserId) -> DomainResult<Vec<RoleBinding>> {
        let bindings = self.bindings.list_bindings_for_user(id).await?;
        self.users.delete_user(id).await?;
        self.liveness.deactivate(id);

        Ok(bindings)
    }

    /// Deletes a service account with its tokens, sessions and access, in
    /// one transaction, and denies it every action from now on. The caller
    /// holds the access lock, so no assignment is added meanwhile.
    pub async fn delete_service_account(&self, id: UserId) -> DomainResult<DeletedServiceAccount> {
        if self.service_accounts.get_service_account(id).await?.is_none() {
            return Err(DomainError::NotFound("service account not found".into()));
        }

        let user = self.users.get_user(id).await?;
        let tokens = self.api_keys.list_api_keys(id).await?.len();
        let bindings = self.bindings.list_bindings_for_user(id).await?;
        let assignments: Vec<_> =
            self.service_accounts.list_assignments().await?.into_iter().filter(|a| a.user_id == Some(id)).collect();
        let groups: Vec<_> =
            self.service_accounts.list_memberships().await?.into_iter().filter(|(_, u)| *u == id).collect();

        self.users.delete_service_account(id).await?;
        self.liveness.deactivate(id);

        for (group, _) in groups {
            self.access.remove_member(group, id);
        }

        // The account is gone and denied already: a link that stays behind
        // grants nothing, so it is logged, not returned.
        for a in &assignments {
            if let Err(e) = self.access.unlink_assignment(a.id) {
                tracing::warn!(assignment = %a.id, error = %e, "could not unlink a deleted service account's access");
            }
        }

        Ok(DeletedServiceAccount { name: user.display_name, bindings, assignments: assignments.len(), tokens })
    }

    async fn set_disabled(&self, id: UserId, disabled: bool) -> DomainResult<()> {
        if !self.users.set_user_disabled(id, disabled).await? {
            return Err(DomainError::NotFound("user not found".into()));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests;
