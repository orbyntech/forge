//! Who a deploy webhook's deliveries run as. By default they run as the
//! person who created or last changed the webhook; a webhook can instead
//! run as a service account (D-159), either one that exists or one made for
//! the webhook and allowed to deploy only its target.
//!
//! Authorization stays with the caller: the API handler checks that the
//! person may manage service accounts, hand out the profile at the scope
//! and deploy the target before it calls in here.

use std::sync::Arc;

use forge_core::model::User;
use forge_core::permissions::{
    AccessPolicy, PermissionProfile, PermissionRepository, PrincipalLiveness, ProfileAssignment, ServiceAccount,
    builtin_name,
};
use forge_core::ports::UserRepository;
use forge_core::{Clock, DomainError, DomainResult, EntityRef, Principal, ProfileAssignmentId, Role, UserId};

use crate::access::{self, Deps};

/// The built-in role a webhook's own service account gets: the narrowest
/// one that holds both `deploy` (services) and `stack.manage` (stacks).
pub const WEBHOOK_ROLE: Role = Role::Developer;

/// Longest part of the webhook's name kept in its service account's name.
const MAX_SLUG: usize = 24;

/// Checks and makes the service accounts webhooks run as.
#[derive(Debug, Clone)]
pub struct WebhookRunAs {
    pub accounts: Arc<dyn PermissionRepository>,
    pub users: Arc<dyn UserRepository>,
    pub policy: Arc<dyn AccessPolicy>,
    pub liveness: Arc<dyn PrincipalLiveness>,
    pub clock: Arc<dyn Clock>,
}

/// What [`WebhookRunAs::provision`] makes an account for.
#[derive(Debug, Clone)]
pub struct NewRunAs<'a> {
    /// The webhook's name, part of the account's name and description.
    pub webhook_name: &'a str,
    /// The person who answers for the account.
    pub owner: UserId,
    /// Who asked, as recorded on the account and the assignment.
    pub by: &'a Principal,
    /// The only place the account may act: the webhook's service, or the
    /// environment of its stack.
    pub scope: EntityRef,
}

/// A service account made for a webhook, with its one assignment.
#[derive(Debug, Clone)]
pub struct Provisioned {
    pub user: User,
    pub account: ServiceAccount,
    pub assignment: ProfileAssignment,
    pub profile: PermissionProfile,
}

impl WebhookRunAs {
    fn deps(&self) -> Deps<'_> {
        Deps { store: self.accounts.as_ref(), policy: self.policy.as_ref(), clock: self.clock.as_ref() }
    }

    /// Checks that `id` can run a webhook: a service account, enabled, whose
    /// owner is active. A person's id is refused: a webhook runs as a person
    /// only as its creator.
    pub async fn check(&self, id: UserId) -> DomainResult<ServiceAccount> {
        let Some(account) = self.accounts.get_service_account(id).await? else {
            return Err(DomainError::Invalid("run_as must be a service account, not a person".into()));
        };

        let user = self.users.get_user(id).await?;

        if user.disabled || self.liveness.is_inactive(id) {
            return Err(DomainError::Invalid("the service account is disabled, or its owner is".into()));
        }

        Ok(account)
    }

    /// The built-in profile a webhook's own account gets, and its actions,
    /// so the caller can check it holds them all at the scope first.
    pub async fn profile(&self) -> DomainResult<(PermissionProfile, Vec<forge_core::Action>)> {
        let name = builtin_name(WEBHOOK_ROLE);
        let profile = self
            .accounts
            .list_profiles()
            .await?
            .into_iter()
            .find(|p| p.builtin && p.archived_at.is_none() && p.name == name)
            .ok_or_else(|| DomainError::internal(format!("the built-in profile {name} is missing")))?;
        let actions = access::current_actions(self.deps(), &profile).await?;

        Ok((profile, actions))
    }

    /// Makes a service account for a webhook and gives it the
    /// [`WEBHOOK_ROLE`] profile at `req.scope` only. The caller holds the
    /// access lock across its own checks and this call.
    ///
    /// Compensated, not atomic: the account (user and record in one
    /// transaction) is stored first; when the assignment then fails, the
    /// account is disabled, so it never lingers able to act.
    pub async fn provision(&self, req: &NewRunAs<'_>) -> DomainResult<Provisioned> {
        if self.accounts.get_service_account(req.owner).await?.is_some() {
            return Err(DomainError::Invalid("a service account's owner must be a person".into()));
        }

        let (profile, _) = self.profile().await?;
        let now = self.clock.now();
        let id = UserId::new();
        let username = format!("svc-{}", account_name(req.webhook_name, id));

        if self.users.find_user_by_username(&username).await?.is_some() {
            return Err(DomainError::Conflict(format!("`{username}` exists")));
        }

        let user = User {
            id,
            username: Some(username.clone()),
            email: None,
            display_name: username,
            // No password, passkey, authenticator or SSO link: tokens only.
            password_hash: None,
            totp_secret_sealed: None,
            oidc_subject: None,
            disabled: false,
            created_at: now,
        };
        let account = ServiceAccount {
            user_id: id,
            owner_id: req.owner,
            description: description(req.webhook_name),
            created_by: req.by.to_string(),
            created_at: now,
        };
        self.accounts.create_service_account(&user, &account).await?;
        self.liveness.set_owner(id, req.owner);

        let assignment = ProfileAssignment {
            id: ProfileAssignmentId::new(),
            user_id: Some(id),
            group_id: None,
            profile_id: profile.id,
            scope: req.scope.clone(),
            expires_at: None,
            window: None,
            created_by: req.by.to_string(),
            created_at: now,
        };

        if let Err(e) = access::assign(self.deps(), &assignment).await {
            self.disable(id).await;

            return Err(e);
        }

        Ok(Provisioned { user, account, assignment, profile })
    }

    /// Undoes [`Self::provision`] when the webhook it was made for could not
    /// be stored: removes the assignment and disables the account. A failure
    /// is logged; the account is disabled first, so it cannot act either way.
    pub async fn withdraw(&self, p: &Provisioned) {
        self.disable(p.user.id).await;

        if let Err(e) = access::unassign(self.deps(), p.assignment.id).await {
            tracing::error!(assignment = %p.assignment.id, error = %e, "removing a webhook account's assignment failed");
        }
    }

    async fn disable(&self, id: UserId) {
        self.liveness.deactivate(id);

        if let Err(e) = self.accounts.set_service_account_disabled(id, true).await {
            tracing::error!(account = %id, error = %e, "disabling a webhook's service account failed");
        }
    }
}

/// `wh-<webhook name as [a-z0-9-]>-<6 hex of the id>`: a valid service
/// account name (3 to 40 of `a-z`, `0-9` and `-`), unique by its suffix.
#[must_use]
pub fn account_name(webhook_name: &str, id: UserId) -> String {
    let mut slug = String::new();

    for c in webhook_name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }

        if slug.len() >= MAX_SLUG {
            break;
        }
    }

    let slug = slug.trim_end_matches('-');
    let suffix: String = id.to_string().chars().filter(char::is_ascii_hexdigit).take(6).collect();

    if slug.is_empty() { format!("wh-{suffix}") } else { format!("wh-{slug}-{suffix}") }
}

fn description(webhook_name: &str) -> String {
    let name: String = webhook_name.chars().filter(|c| !c.is_control()).take(100).collect();

    format!("Runs the deliveries of deploy webhook \"{name}\".")
}

#[cfg(test)]
mod tests;
