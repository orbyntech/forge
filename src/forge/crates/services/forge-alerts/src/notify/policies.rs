//! Policies and delivery history.

use std::collections::{HashMap, HashSet};

use forge_core::alerts::RuleScope;
use forge_core::notifications::{
    ChannelKind, Delivery, DeliveryAttempt, DeliveryFilter, MAX_POLICIES, MAX_POLICY_CHANNELS, MAX_POLICY_EMAIL_ROLES,
    MAX_POLICY_EMAIL_USERS, MAX_POLICY_RULES, NotificationPolicy, PolicyEvent, REPEAT_RANGE_SECS,
};
use forge_core::{
    AlertRuleId, ChannelId, DeliveryId, DomainError, DomainResult, NotificationPolicyId, Principal, Role, UserId,
    WorkspaceId,
};

use super::*;

impl Notifier {
    /// Lists the notification policies of a workspace.
    pub async fn policies(&self, workspace: WorkspaceId) -> DomainResult<Vec<NotificationPolicy>> {
        self.store.list_policies(Some(workspace)).await
    }

    /// One notification policy by id.
    pub async fn policy(&self, id: NotificationPolicyId) -> DomainResult<NotificationPolicy> {
        self.store.get_policy(id).await?.ok_or_else(|| DomainError::NotFound("notification policy".into()))
    }

    /// Checks a policy's fields against the workspace it belongs to.
    pub(crate) async fn check_policy(&self, workspace: WorkspaceId, input: PolicyInput) -> DomainResult<PolicyInput> {
        let name = clean_name(&input.name)?;
        let mut events = Vec::new();

        for e in &input.events {
            if !events.contains(e) {
                events.push(*e);
            }
        }

        if events.is_empty() {
            return Err(DomainError::Invalid("events: at least one of fired, resolved".into()));
        }

        if let Some(secs) = input.repeat_interval_secs {
            if !REPEAT_RANGE_SECS.contains(&secs) {
                return Err(DomainError::Invalid(format!(
                    "repeat_interval_secs: {} to {} seconds",
                    REPEAT_RANGE_SECS.start(),
                    REPEAT_RANGE_SECS.end()
                )));
            }

            if !events.contains(&PolicyEvent::Fired) {
                return Err(DomainError::Invalid("repeat_interval_secs: reminders need the fired event".into()));
            }
        }

        let mut channels = Vec::new();

        for c in &input.channels {
            if !channels.contains(c) {
                channels.push(*c);
            }
        }

        let mut email_users = input.email_users.clone();
        email_users.sort();
        email_users.dedup();
        let mut email_roles: Vec<Role> = Vec::new();

        for r in &input.email_roles {
            if !email_roles.contains(r) {
                email_roles.push(*r);
            }
        }

        if email_users.len() > MAX_POLICY_EMAIL_USERS {
            return Err(DomainError::Invalid(format!("email_users: at most {MAX_POLICY_EMAIL_USERS}")));
        }

        if email_roles.len() > MAX_POLICY_EMAIL_ROLES {
            return Err(DomainError::Invalid(format!("email_roles: at most {MAX_POLICY_EMAIL_ROLES}")));
        }

        let people = !email_users.is_empty() || !email_roles.is_empty();
        let email_channel = match (input.email_channel, people) {
            (None, true) => {
                return Err(DomainError::Invalid(
                    "email_channel: required to email users or roles; name the email channel that sends".into(),
                ));
            }
            // Without people the channel has nothing to send: it is dropped.
            (_, false) => None,
            (Some(c), true) => Some(c),
        };

        if channels.len() > MAX_POLICY_CHANNELS || (channels.is_empty() && !people) {
            return Err(DomainError::Invalid(format!(
                "channels: 1 to {MAX_POLICY_CHANNELS} (or none when the policy emails users or roles)"
            )));
        }

        let known: HashMap<ChannelId, ChannelKind> =
            self.store.list_channels(workspace).await?.into_iter().map(|c| (c.id, c.kind)).collect();

        if let Some(missing) = channels.iter().find(|c| !known.contains_key(c)) {
            return Err(DomainError::Invalid(format!("channels: no channel {missing}")));
        }

        if let Some(c) = email_channel {
            match known.get(&c) {
                Some(ChannelKind::Email) => {}
                Some(_) => return Err(DomainError::Invalid(format!("email_channel: {c} is not an email channel"))),
                None => return Err(DomainError::Invalid(format!("email_channel: no channel {c}"))),
            }
        }

        if !email_users.is_empty() {
            self.people.check_members(workspace, &email_users).await?;
        }

        let mut rules = input.rules.clone();
        rules.sort();
        rules.dedup();

        if rules.len() > MAX_POLICY_RULES {
            return Err(DomainError::Invalid(format!("rules: at most {MAX_POLICY_RULES}")));
        }

        if !rules.is_empty() {
            let known: HashSet<AlertRuleId> =
                self.alerts.list_rules(Some(workspace)).await?.into_iter().map(|r| r.id).collect();

            if let Some(missing) = rules.iter().find(|r| !known.contains(r)) {
                return Err(DomainError::Invalid(format!("rules: no alert rule {missing}")));
            }
        }

        let scope_size = input.scope.as_ref().map_or(0, RuleScope::len);
        if scope_size > 500 {
            return Err(DomainError::Invalid("scope: at most 500 ids".into()));
        }

        Ok(PolicyInput { name, events, channels, rules, email_channel, email_users, email_roles, ..input })
    }

    /// The users a policy emails by name who have no email address: they
    /// are skipped until they set one.
    pub async fn policy_warnings(&self, p: &NotificationPolicy) -> DomainResult<Vec<UserId>> {
        Ok(self.policies_warnings(std::slice::from_ref(p)).await?.into_iter().next().unwrap_or_default())
    }

    /// [`Notifier::policy_warnings`] of many policies, in one read.
    pub async fn policies_warnings(&self, ps: &[NotificationPolicy]) -> DomainResult<Vec<Vec<UserId>>> {
        let mut all: Vec<UserId> = ps.iter().flat_map(|p| p.email_users.iter().copied()).collect();
        all.sort();
        all.dedup();
        let missing: HashSet<UserId> = self.people.without_email(&all).await?.into_iter().collect();

        Ok(ps.iter().map(|p| p.email_users.iter().copied().filter(|u| missing.contains(u)).collect()).collect())
    }

    /// Creates a notification policy in a workspace.
    pub async fn create_policy(
        &self,
        workspace: WorkspaceId,
        input: PolicyInput,
        by: Principal,
    ) -> DomainResult<NotificationPolicy> {
        let input = self.check_policy(workspace, input).await?;

        if self.store.list_policies(Some(workspace)).await?.len() >= MAX_POLICIES {
            return Err(DomainError::Conflict(format!("a workspace has at most {MAX_POLICIES} notification policies")));
        }

        let now = self.clock.now();
        let policy = NotificationPolicy {
            id: NotificationPolicyId::new(),
            workspace_id: workspace,
            name: input.name,
            enabled: input.enabled,
            min_severity: input.min_severity,
            rules: input.rules,
            scope: input.scope,
            events: input.events,
            repeat_interval_secs: input.repeat_interval_secs,
            channels: input.channels,
            email_channel: input.email_channel,
            email_users: input.email_users,
            email_roles: input.email_roles,
            created_by: by,
            created_at: now,
            updated_at: now,
        };
        self.store.put_policy(&policy).await?;

        Ok(policy)
    }

    /// Replaces a notification policy's settings.
    pub async fn update_policy(
        &self,
        id: NotificationPolicyId,
        input: PolicyInput,
    ) -> DomainResult<NotificationPolicy> {
        let old = self.policy(id).await?;
        let input = self.check_policy(old.workspace_id, input).await?;
        let policy = NotificationPolicy {
            name: input.name,
            enabled: input.enabled,
            min_severity: input.min_severity,
            rules: input.rules,
            scope: input.scope,
            events: input.events,
            repeat_interval_secs: input.repeat_interval_secs,
            channels: input.channels,
            email_channel: input.email_channel,
            email_users: input.email_users,
            email_roles: input.email_roles,
            updated_at: self.clock.now(),
            ..old
        };
        self.store.put_policy(&policy).await?;

        Ok(policy)
    }

    /// Deletes a notification policy and returns it.
    pub async fn delete_policy(&self, id: NotificationPolicyId) -> DomainResult<NotificationPolicy> {
        let policy = self.policy(id).await?;
        self.store.delete_policy(id).await?;

        Ok(policy)
    }

    // ---- history ---------------------------------------------------------

    /// Lists deliveries matching `filter`, at most `limit`.
    pub async fn deliveries(&self, filter: &DeliveryFilter, limit: u32) -> DomainResult<Vec<Delivery>> {
        self.store.list_deliveries(filter, limit).await
    }

    /// One delivery with its attempts.
    pub async fn delivery(&self, id: DeliveryId) -> DomainResult<(Delivery, Vec<DeliveryAttempt>)> {
        let d = self.store.get_delivery(id).await?.ok_or_else(|| DomainError::NotFound("delivery".into()))?;
        let attempts = self.store.delivery_attempts(id).await?;

        Ok((d, attempts))
    }

    /// The `Message-ID` of the email a delivery was tried with, to look for
    /// in a mailbox or a mail server's log. `None` when it is no email, was
    /// not tried yet, or its channel is gone.
    pub async fn message_id(&self, d: &Delivery) -> DomainResult<Option<String>> {
        if d.attempts == 0 {
            return Ok(None);
        }

        let channel = self.store.get_channel(d.channel_id).await?.filter(|c| c.kind == ChannelKind::Email);

        Ok(channel.map(|_| self.mail.message_id(d.id)))
    }
}
