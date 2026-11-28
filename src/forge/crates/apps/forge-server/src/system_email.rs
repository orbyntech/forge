//! The system email channel (#57): one email channel, picked by a platform
//! administrator, that Forge uses for mail to people about their own account
//! (password reset links and "your password was changed" notices), apart
//! from alerting. Other account mail can use it later.
//!
//! Email settings live on notification channels (SMTP server, sender,
//! sealed password), so the system email is a pointer to one of them, kept
//! in the instance setting [`SETTING_KEY`]. The channel is used for its SMTP
//! server, sender and subject prefix only; its recipients stay for alerts.
//! Turning the channel off or deleting it stops system email as well.

use std::sync::Arc;

use forge_alerts::notify::direct::DirectMail;
use forge_alerts::notify::{Notifier, SendOutcome};
use forge_core::notifications::{Channel, ChannelKind};
use forge_core::ports::SettingsRepository;
use forge_core::{ChannelId, DomainError, DomainResult, Timestamp};
use serde::Serialize;

/// The instance setting that names the system email channel (its id).
pub const SETTING_KEY: &str = "email.system_channel";
/// Audit action of choosing the system email channel.
pub const AUDIT_UPDATE: &str = "server.system_email.update";
/// Audit action of clearing it.
pub const AUDIT_CLEAR: &str = "server.system_email.clear";
/// Audit action of a test message.
pub const AUDIT_TEST: &str = "server.system_email.test";

/// Whether system email can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SystemEmailStatus {
    /// No channel is chosen.
    NotSet,
    /// The chosen channel can send.
    Ready,
    /// The chosen channel was deleted.
    ChannelMissing,
    /// The chosen channel is turned off.
    ChannelOff,
}

/// The system email channel as people see it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SystemEmailView {
    pub status: SystemEmailStatus,
    /// The chosen channel (`null` when none).
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    /// The workspace that owns the channel.
    pub workspace_id: Option<String>,
    /// The sender of system email (the channel's `from`).
    pub from: Option<String>,
}

/// Why a system email was not sent.
#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error("no usable system email channel is set")]
    NotConfigured,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// Reads and changes the system email channel and sends through it.
#[derive(Debug, Clone)]
pub struct SystemEmail {
    settings: Arc<dyn SettingsRepository>,
    notifier: Notifier,
}

impl SystemEmail {
    /// The service over the settings store and the alert notifier (which
    /// owns the channels and the SMTP transport).
    #[must_use]
    pub fn new(settings: Arc<dyn SettingsRepository>, notifier: Notifier) -> Self {
        Self { settings, notifier }
    }

    /// The chosen channel id, if any. A stored value that is not an id is
    /// treated as not set (with a warning): nothing could be sent with it.
    async fn channel_id(&self) -> DomainResult<Option<ChannelId>> {
        let all = self.settings.all_settings().await?;
        let Some((_, value)) = all.into_iter().find(|(k, _)| k == SETTING_KEY) else { return Ok(None) };

        match value.trim().parse::<ChannelId>() {
            Ok(id) => Ok(Some(id)),
            Err(_) => {
                tracing::warn!(key = SETTING_KEY, "ignoring a system email setting that is not a channel id");
                Ok(None)
            }
        }
    }

    /// The chosen channel and its status. `None` with `NotSet`.
    async fn lookup(&self) -> DomainResult<(Option<ChannelId>, Option<Channel>, SystemEmailStatus)> {
        let Some(id) = self.channel_id().await? else { return Ok((None, None, SystemEmailStatus::NotSet)) };

        let channel = match self.notifier.channel(id).await {
            Ok(c) => c,
            Err(DomainError::NotFound(_)) => return Ok((Some(id), None, SystemEmailStatus::ChannelMissing)),
            Err(e) => return Err(e),
        };

        // A channel turned into another kind is as good as gone.
        if channel.kind != ChannelKind::Email {
            return Ok((Some(id), None, SystemEmailStatus::ChannelMissing));
        }

        let status = if channel.enabled { SystemEmailStatus::Ready } else { SystemEmailStatus::ChannelOff };

        Ok((Some(id), Some(channel), status))
    }

    /// The view for the console and the CLI.
    pub async fn view(&self) -> DomainResult<SystemEmailView> {
        let (id, channel, status) = self.lookup().await?;

        Ok(SystemEmailView {
            status,
            channel_id: id.map(|i| i.to_string()),
            channel_name: channel.as_ref().map(|c| c.name.clone()),
            workspace_id: channel.as_ref().map(|c| c.workspace_id.to_string()),
            from: channel.as_ref().and_then(|c| c.email.as_ref()).map(|e| e.from.clone()),
        })
    }

    /// The channel when system email can be sent now.
    pub async fn ready(&self) -> DomainResult<Option<Channel>> {
        let (_, channel, status) = self.lookup().await?;

        Ok(channel.filter(|_| status == SystemEmailStatus::Ready))
    }

    /// Chooses the channel (`Some`) or clears the choice (`None`). Only an
    /// existing email channel can be chosen (`NotFound`, `Invalid`).
    pub async fn set(&self, channel: Option<ChannelId>, now: Timestamp) -> DomainResult<()> {
        let Some(id) = channel else { return self.settings.delete_setting(SETTING_KEY).await };

        let c = self.notifier.channel(id).await?;

        if c.kind != ChannelKind::Email {
            return Err(DomainError::Invalid("channel_id: choose an email channel".into()));
        }

        self.settings.put_setting(SETTING_KEY, &id.to_string(), now).await
    }

    /// Sends one email through the system email channel, now, once.
    pub async fn send(&self, mail: &DirectMail) -> Result<SendOutcome, SendError> {
        let channel = self.ready().await?.ok_or(SendError::NotConfigured)?;

        Ok(self.notifier.send_direct(&channel, mail).await)
    }
}
