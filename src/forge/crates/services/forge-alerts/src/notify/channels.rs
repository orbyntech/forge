//! Channels: list, check, create, update, delete and test.

use forge_core::notifications::{
    Channel, ChannelKind, Delivery, DeliveryAttempt, DeliveryEvent, DeliveryFilter, DeliveryStatus, MAX_CHANNELS,
};
use forge_core::notifications::{
    EmailSettings, MAX_EMAIL_ADDRESS, MAX_EMAIL_RECIPIENTS, MAX_SMTP_PASSWORD, MAX_SMTP_USERNAME, MAX_SUBJECT_PREFIX,
    SmtpTls,
};
use forge_core::{ChannelId, DeliveryId, DomainError, DomainResult, Principal, Timestamp, VaultItemId, WorkspaceId};

use self::target::{parse_smtp_host, parse_target};

use super::*;

impl Notifier {
    /// Lists the channels of a workspace.
    pub async fn channels(&self, workspace: WorkspaceId) -> DomainResult<Vec<Channel>> {
        self.store.list_channels(workspace).await
    }

    /// One channel by id.
    pub async fn channel(&self, id: ChannelId) -> DomainResult<Channel> {
        self.store.get_channel(id).await?.ok_or_else(|| DomainError::NotFound("notification channel".into()))
    }

    pub(crate) fn check_channel(input: &ChannelInput) -> DomainResult<String> {
        if input.kind == ChannelKind::Slack && input.secret_item.is_some() {
            return Err(DomainError::Invalid(
                "secret_item: only webhook channels sign their messages; a Slack-compatible URL is its own secret"
                    .into(),
            ));
        }

        match (input.kind, &input.email) {
            (ChannelKind::Email, None) => {
                return Err(DomainError::Invalid("email: required for an email channel".into()));
            }
            (ChannelKind::Email, Some(_)) if input.url.is_some() => {
                return Err(DomainError::Invalid("url: an email channel has no URL".into()));
            }
            (ChannelKind::Email, Some(_)) if input.secret_item.is_some() => {
                return Err(DomainError::Invalid("secret_item: email messages are not signed".into()));
            }
            (ChannelKind::Webhook | ChannelKind::Slack, Some(_)) => {
                return Err(DomainError::Invalid("email: only for an email channel".into()));
            }
            _ => {}
        }

        clean_name(&input.name)
    }

    /// Checks an email channel's settings and seals its password. `old` is
    /// the stored channel on an update: its password is kept when no new
    /// one is given and the user name stays set.
    pub(crate) fn check_email(
        &self,
        id: ChannelId,
        input: &EmailInput,
        old: Option<&Channel>,
    ) -> DomainResult<CheckedEmail> {
        let bad = |m: String| DomainError::Invalid(m);
        let mut settings = self.check_smtp(input)?;

        if input.to.is_empty() || input.to.len() > MAX_EMAIL_RECIPIENTS {
            return Err(bad(format!("to: 1 to {MAX_EMAIL_RECIPIENTS} recipients")));
        }

        for raw in &input.to {
            let a = self.address("to", raw)?;
            if !settings.to.contains(&a) {
                settings.to.push(a);
            }
        }

        let (host, port, username) = (settings.smtp_host.clone(), settings.smtp_port, settings.username.clone());
        let sealed = match (&input.password, username.as_deref()) {
            (_, None) => self.secrets.seal_url(id, "")?,
            (Some(p), Some(_)) => self.secrets.seal_url(id, p)?,
            (None, Some(u)) => match old {
                // Only an email channel's sealed value is a password, and it
                // is kept only for the same server, TLS mode and user: a
                // changed host must not receive the stored password.
                Some(c)
                    if c.kind == ChannelKind::Email
                        && c.email.as_ref().is_some_and(|e| same_server(e, &settings, u)) =>
                {
                    c.sealed_url.clone()
                }
                _ => {
                    return Err(bad(
                        "password: required with a new username, or when the SMTP host, port or TLS mode changes"
                            .into(),
                    ));
                }
            },
        };

        let scheme = if input.tls == SmtpTls::Tls { "smtps" } else { "smtp" };
        let shown = if host.contains(':') { format!("[{host}]") } else { host };

        Ok(CheckedEmail { target: format!("{scheme}://{shown}:{port}"), settings, sealed })
    }

    /// Checks the SMTP part of email settings as a person wrote them: server,
    /// port, TLS mode, user name, password shape, sender and subject prefix
    /// (not the recipients, which come back empty). Shared by email channels
    /// and the system email (#57).
    pub fn check_smtp(&self, input: &EmailInput) -> DomainResult<EmailSettings> {
        let bad = |m: String| DomainError::Invalid(m);
        let port = input.smtp_port.unwrap_or_else(|| input.tls.default_port());
        if port == 0 {
            return Err(bad("smtp_port: 1 to 65535".into()));
        }

        let host =
            parse_smtp_host(&input.smtp_host, port, self.config.rules).map_err(|e| bad(format!("smtp_host: {e}")))?;
        let username = input.username.as_deref().map(str::trim).filter(|u| !u.is_empty());
        if let Some(u) = username
            && (u.len() > MAX_SMTP_USERNAME || u.chars().any(char::is_control))
        {
            return Err(bad(format!("username: at most {MAX_SMTP_USERNAME} bytes, without control characters")));
        }

        if input.tls == SmtpTls::None {
            if !self.config.rules.allow_http {
                return Err(bad("tls: `none` sends mail unencrypted; use `starttls` or `tls` (an operator can allow unencrypted targets with [alerts] webhook_allow_http)".into()));
            }

            if username.is_some() {
                return Err(bad("username: a password is never sent without TLS; use `starttls` or `tls`".into()));
            }
        }

        if let Some(p) = &input.password {
            if username.is_none() {
                return Err(bad("password: needs a username".into()));
            }

            if p.is_empty() || p.len() > MAX_SMTP_PASSWORD || p.contains(['\r', '\n', '\0']) {
                return Err(bad(format!("password: 1 to {MAX_SMTP_PASSWORD} bytes, one line")));
            }
        }

        let from = self.address("from", &input.from)?;
        let subject_prefix = input.subject_prefix.as_deref().map(str::trim).filter(|p| !p.is_empty());
        if let Some(p) = subject_prefix
            && (p.chars().count() > MAX_SUBJECT_PREFIX || p.chars().any(char::is_control))
        {
            return Err(bad(format!("subject_prefix: at most {MAX_SUBJECT_PREFIX} characters, one line")));
        }

        Ok(EmailSettings {
            smtp_host: host,
            smtp_port: port,
            tls: input.tls,
            username: username.map(str::to_owned),
            password_set: username.is_some(),
            from,
            to: Vec::new(),
            subject_prefix: subject_prefix.map(str::to_owned),
        })
    }

    pub(crate) fn address(&self, field: &str, raw: &str) -> DomainResult<String> {
        let raw = raw.trim();
        if raw.is_empty() || raw.len() > MAX_EMAIL_ADDRESS {
            return Err(DomainError::Invalid(format!("{field}: an address of 1 to {MAX_EMAIL_ADDRESS} bytes")));
        }

        self.mail.mailbox(raw).map_err(|_| DomainError::Invalid(format!("{field}: `{raw}` is not an email address")))
    }

    /// Refuses a signing secret that is missing or too short to sign with.
    pub(crate) async fn check_secret(&self, workspace: WorkspaceId, item: Option<VaultItemId>) -> DomainResult<()> {
        let Some(item) = item else { return Ok(()) };
        let secret = self.secrets.signing_secret(workspace, item).await.map_err(|e| match e {
            DomainError::NotFound(_) => DomainError::Invalid("secret_item: no such vault item".into()),
            other => other,
        })?;

        if secret.len() < MIN_SIGNING_SECRET {
            return Err(DomainError::Invalid(format!(
                "secret_item: the vault item's password is shorter than {MIN_SIGNING_SECRET} bytes; use a longer, random one"
            )));
        }

        Ok(())
    }

    /// Creates a notification channel.
    pub async fn create_channel(
        &self,
        workspace: WorkspaceId,
        input: ChannelInput,
        by: Principal,
    ) -> DomainResult<Channel> {
        let name = Self::check_channel(&input)?;
        let id = ChannelId::new();

        let (target, sealed_url, email) = match &input.email {
            Some(e) => {
                let c = self.check_email(id, e, None)?;
                (c.target, c.sealed, Some(c.settings))
            }
            None => {
                let url = input.url.as_deref().ok_or_else(|| DomainError::Invalid("url: required".into()))?;
                let t = parse_target(url, self.config.rules).map_err(|e| DomainError::Invalid(format!("url: {e}")))?;
                let sealed = self.secrets.seal_url(id, t.url.as_str())?;
                (t.display, sealed, None)
            }
        };

        self.check_secret(workspace, input.secret_item).await?;

        if self.store.list_channels(workspace).await?.len() >= MAX_CHANNELS {
            return Err(DomainError::Conflict(format!("a workspace has at most {MAX_CHANNELS} notification channels")));
        }

        let now = self.clock.now();
        let channel = Channel {
            id,
            workspace_id: workspace,
            name,
            kind: input.kind,
            enabled: input.enabled,
            target,
            sealed_url,
            email,
            secret_item: input.secret_item,
            created_by: by,
            created_at: now,
            updated_at: now,
        };
        self.store.put_channel(&channel).await?;

        Ok(channel)
    }

    /// Replaces a channel's settings.
    pub async fn update_channel(&self, id: ChannelId, input: ChannelInput) -> DomainResult<Channel> {
        let old = self.channel(id).await?;
        let name = Self::check_channel(&input)?;
        self.check_secret(old.workspace_id, input.secret_item).await?;

        let (target, sealed_url, email) = match (&input.email, input.url.as_deref()) {
            (Some(e), _) => {
                let c = self.check_email(id, e, Some(&old))?;
                (c.target, c.sealed, Some(c.settings))
            }
            (None, Some(url)) => {
                let t = parse_target(url, self.config.rules).map_err(|e| DomainError::Invalid(format!("url: {e}")))?;
                let sealed = self.secrets.seal_url(id, t.url.as_str())?;
                (t.display, sealed, None)
            }
            // An email channel's sealed value is a password, not a URL.
            (None, None) if old.kind == ChannelKind::Email => {
                return Err(DomainError::Invalid("url: required to turn an email channel into a URL channel".into()));
            }
            (None, None) => (old.target.clone(), old.sealed_url.clone(), None),
        };

        let channel = Channel {
            name,
            kind: input.kind,
            enabled: input.enabled,
            target,
            sealed_url,
            email,
            secret_item: input.secret_item,
            updated_at: self.clock.now(),
            ..old
        };
        self.store.put_channel(&channel).await?;

        Ok(channel)
    }

    /// Deletes a channel no policy uses. Its deliveries stay as history.
    pub async fn delete_channel(&self, id: ChannelId) -> DomainResult<Channel> {
        let channel = self.channel(id).await?;
        let users: Vec<String> = self
            .store
            .list_policies(Some(channel.workspace_id))
            .await?
            .into_iter()
            .filter(|p| p.channels.contains(&id) || p.email_channel == Some(id))
            .map(|p| p.name)
            .collect();

        if !users.is_empty() {
            return Err(DomainError::Conflict(format!(
                "the channel is used by {}: remove it from the policy first",
                users.join(", ")
            )));
        }

        self.store.delete_channel(id).await?;

        Ok(channel)
    }

    /// Sends one test message now and returns what happened. One attempt, no
    /// retry: the person is waiting for the answer. Refused while the last
    /// test to this channel is younger than the cooldown, so the endpoint
    /// cannot be used to hammer a receiver.
    pub async fn test_channel(&self, id: ChannelId) -> Result<(Delivery, Vec<DeliveryAttempt>), TestError> {
        let channel = self.channel(id).await?;
        if !channel.enabled {
            return Err(DomainError::Conflict("the channel is turned off".into()).into());
        }

        let now = self.clock.now();
        let recent = DeliveryFilter { channel: Some(id), ..DeliveryFilter::default() };
        let cooldown = ms(self.config.test_cooldown);
        let last_test = self
            .store
            .list_deliveries(&recent, 50)
            .await?
            .into_iter()
            .filter(|d| d.event == DeliveryEvent::Test)
            .map(|d| d.created_at.0)
            .max();

        if let Some(at) = last_test.filter(|at| now.0 - at < cooldown) {
            let wait = (cooldown - (now.0 - at) + 999) / 1000;
            return Err(TestError::Cooldown(u64::try_from(wait).unwrap_or(1)));
        }

        let did = DeliveryId::new();
        let d = Delivery {
            id: did,
            workspace_id: channel.workspace_id,
            alarm_id: None,
            event: DeliveryEvent::Test,
            occurrence: 0,
            policy_id: None,
            channel_id: channel.id,
            dedupe_key: format!("test|{did}"),
            status: DeliveryStatus::Pending,
            attempts: 0,
            // Not due for the background loop: this call sends it, so the
            // answer below is the attempt's result and not "sending".
            next_attempt_at: Timestamp(now.0 + ms(self.config.lease)),
            lease_until: None,
            last_error: None,
            last_http_status: None,
            detail: None,
            silence_id: None,
            after_silence: false,
            released_at: None,
            created_at: now,
            finished_at: None,
            channel_name: channel.name.clone(),
            policy_name: String::new(),
            alarm_title: String::new(),
            resource: None,
            recipients: None,
        };
        self.store.add_deliveries(std::slice::from_ref(&d)).await?;
        self.dispatch_one(d).await?;

        Ok(self.delivery(did).await?)
    }
}
