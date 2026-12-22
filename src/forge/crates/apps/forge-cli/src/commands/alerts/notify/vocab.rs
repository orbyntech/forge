//! Endpoint paths, limits and the value enums the commands take.

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

pub(crate) const CHANNELS: &str = "/api/v1/notification-channels";
pub(crate) const POLICIES: &str = "/api/v1/notification-policies";
pub(crate) const DELIVERIES: &str = "/api/v1/notification-deliveries";
pub(crate) const VAULT_ITEMS: &str = "/api/v1/vault/items";
pub(crate) const USERS: &str = "/api/v1/users";

/// The reminder interval the server accepts, in seconds (5 minutes to 7 days).
pub(crate) const REPEAT_SECS: std::ops::RangeInclusive<u32> = 300..=604_800;

/// How a channel speaks.
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// POST of Forge's JSON payload, optionally signed.
    Webhook,
    /// POST of `{"text": …}`: Slack incoming webhooks and compatible receivers.
    Slack,
    /// A plain-text email over SMTP.
    Email,
}

/// How an email channel protects its SMTP connection.
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TlsMode {
    /// STARTTLS, required (port 587 by default).
    #[default]
    Starttls,
    /// Implicit TLS, SMTPS (port 465 by default).
    Tls,
    /// No encryption (port 25 by default); only where the server allows
    /// unencrypted targets, and never with --smtp-user.
    None,
}

/// How bad an alarm is.
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Major,
    Critical,
}

/// What a policy reacts to.
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// The alarm opened (and reminders while it keeps firing).
    Fired,
    /// The alarm closed: it recovered, or tracking ended without recovery.
    Resolved,
}

/// A role whose holders a policy emails (D-117).
#[derive(ValueEnum, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[value(rename_all = "snake_case")]
pub enum EmailRole {
    PlatformAdmin,
    WorkspaceAdmin,
    Operator,
    Developer,
    Dba,
    Auditor,
    /// Shown as Viewer; `customer` is the stored id.
    #[value(alias = "viewer")]
    #[serde(alias = "viewer")]
    Customer,
}

/// `--scope`: the resources a policy is limited to.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeKind {
    /// Alarms on nodes (all of them, or the ones named with --scope-id).
    Servers,
    /// Alarms on services (all of them, or the ones named with --scope-id).
    Services,
    /// Alarms on every resource (removes a stored scope).
    All,
}

/// Where a delivery stands.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Sending,
    Sent,
    Failed,
    Cancelled,
    /// Held back by a silence.
    Suppressed,
}

impl Status {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sending => "sending",
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Suppressed => "suppressed",
        }
    }
}
