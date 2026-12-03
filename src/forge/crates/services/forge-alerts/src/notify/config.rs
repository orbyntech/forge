//! Delivery settings, the inputs of channels and policies, and test errors.

use std::time::Duration;

use forge_core::alerts::{RuleScope, Severity};
use forge_core::notifications::{ChannelKind, PolicyEvent};
use forge_core::notifications::{EmailSettings, SmtpTls};
use forge_core::{AlertRuleId, Backoff, ChannelId, DomainError, Role, UserId, VaultItemId};

use self::target::TargetRules;

use super::*;

/// Limits and settings of delivery.
#[derive(Debug, Clone)]
pub struct NotifyConfig {
    pub rules: TargetRules,
    /// Attempts per delivery before it is `failed`.
    pub max_attempts: u32,
    pub retry: Backoff,
    /// How long one attempt may hold a delivery before another worker may
    /// take it. Longer than the transport's total timeout.
    pub lease: Duration,
    /// The console's public address, for the link in a message (the
    /// runtime setting, else the configured URL; shared, read per message).
    pub public_url: forge_core::public_address::PublicAddress,
    /// Deliveries worked on per dispatch pass, and how many at once.
    pub batch: u32,
    pub concurrency: usize,
    /// Final deliveries are deleted after this long.
    pub retention: Duration,
    /// Due deliveries of one channel taken into a pass. They are sent one
    /// after the other, so a slow receiver holds one place, not the batch.
    pub per_channel: u32,
    /// Timeouts in a row after which a channel is left alone for
    /// `channel_pause`.
    pub pause_after_timeouts: u32,
    pub channel_pause: Duration,
    /// Shortest time between two test messages to one channel.
    pub test_cooldown: Duration,
}

impl Default for NotifyConfig {
    fn default() -> Self {
        Self {
            rules: TargetRules::default(),
            max_attempts: 6,
            retry: Backoff::new(Duration::from_secs(30), Duration::from_secs(15 * 60)),
            lease: Duration::from_secs(60),
            public_url: forge_core::public_address::PublicAddress::default(),
            batch: 50,
            concurrency: 4,
            retention: Duration::from_secs(30 * 24 * 3600),
            per_channel: 2,
            pause_after_timeouts: 2,
            channel_pause: Duration::from_secs(60),
            test_cooldown: Duration::from_secs(10),
        }
    }
}

/// A channel as a person writes it.
#[derive(Clone, PartialEq, Eq)]
pub struct ChannelInput {
    pub name: String,
    pub kind: ChannelKind,
    pub enabled: bool,
    /// Required for a new webhook or Slack channel; `None` keeps the stored
    /// URL on an update.
    pub url: Option<String>,
    pub secret_item: Option<VaultItemId>,
    /// The SMTP settings; required for, and only for, an email channel.
    pub email: Option<EmailInput>,
}

/// An email channel's settings as a person writes them.
#[derive(Clone, PartialEq, Eq)]
pub struct EmailInput {
    pub smtp_host: String,
    /// Default: the usual port of `tls`.
    pub smtp_port: Option<u16>,
    pub tls: SmtpTls,
    /// `None`: no authentication (and no password is kept).
    pub username: Option<String>,
    /// A new password. `None` keeps the stored one while the user name stays.
    pub password: Option<String>,
    pub from: String,
    pub to: Vec<String>,
    pub subject_prefix: Option<String>,
}

impl std::fmt::Debug for EmailInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmailInput")
            .field("smtp_host", &self.smtp_host)
            .field("smtp_port", &self.smtp_port)
            .field("tls", &self.tls)
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .finish_non_exhaustive()
    }
}

/// What an email channel stores: the settings people see, and the sealed
/// password (or sealed nothing).
pub(crate) struct CheckedEmail {
    pub(crate) settings: EmailSettings,
    pub(crate) target: String,
    pub(crate) sealed: String,
}

impl std::fmt::Debug for ChannelInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelInput").field("name", &self.name).field("kind", &self.kind).finish_non_exhaustive()
    }
}

/// A policy as a person writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyInput {
    pub name: String,
    pub enabled: bool,
    pub min_severity: Severity,
    pub rules: Vec<AlertRuleId>,
    pub scope: Option<RuleScope>,
    pub events: Vec<PolicyEvent>,
    pub repeat_interval_secs: Option<u32>,
    pub channels: Vec<ChannelId>,
    /// The email channel that sends to `email_users` and `email_roles`;
    /// required when either is not empty.
    pub email_channel: Option<ChannelId>,
    pub email_users: Vec<UserId>,
    pub email_roles: Vec<Role>,
}

/// What a planning pass did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlanReport {
    pub transitions: usize,
    pub deliveries: usize,
    pub reminders: usize,
    /// Messages added because a silence ended.
    pub after_silence: usize,
    /// Transitions that could not be planned this pass.
    pub failed: usize,
    /// Of those, the ones given up for good.
    pub abandoned: usize,
}

/// Planning failures after which a transition is given up: marked planned
/// with no deliveries and the reason kept. Planning runs every few seconds,
/// so a store that is briefly unreadable does not reach it.
pub const PLAN_FAILURE_LIMIT: u32 = 5;

/// Shortest signing secret, in bytes. A shorter one can be guessed from one
/// captured request.
pub const MIN_SIGNING_SECRET: usize = 16;

/// The detail of a delivery to people that resolved to nobody.
pub const NO_RECIPIENTS: &str = "no recipients";

/// Why a test message was not sent.
#[derive(Debug, thiserror::Error)]
pub enum TestError {
    /// A test went to this channel a moment ago; wait this many seconds.
    #[error("a test message was sent to this channel a moment ago; try again in {0} s")]
    Cooldown(u64),
    #[error(transparent)]
    Domain(#[from] DomainError),
}
