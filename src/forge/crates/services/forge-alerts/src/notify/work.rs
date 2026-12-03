//! The internal state of one dispatch pass.

use std::time::Duration;

use forge_core::alerts::Alarm;
use forge_core::notifications::EmailSettings;
use forge_core::notifications::{Delivery, FailureClass, MAX_NAME, NotificationPolicy};
use forge_core::silences::Silence;
use forge_core::{Backoff, ChannelId, DeliveryId, DomainError, DomainResult, NotificationPolicyId};

use crate::in_scope;

use super::*;

/// What became of one delivery in a pass, and the failure class if an
/// attempt was made and failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) outcome: Outcome,
    pub(crate) error: Option<FailureClass>,
    /// An attempt reached the receiver's answer or its absence.
    pub(crate) attempted: bool,
}

impl Done {
    pub(crate) const fn idle(outcome: Outcome) -> Self {
        Self { outcome, error: None, attempted: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Sent,
    Retried,
    Failed,
    Cancelled,
    Postponed,
    Suppressed,
    /// Another worker has it.
    Skipped,
}

/// Whether a delivery may go out now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gate {
    Send,
    Cancel(&'static str),
    /// Wait for the firing message of the same alarm and channel.
    Wait,
    /// An active silence covers the alarm.
    Suppress(Box<Silence>),
}

/// Whom a delivery speaks to: a channel's own recipients, or one policy's
/// people through an email channel (D-117). Recoveries and the messages
/// after a silence are decided per lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lane {
    pub(crate) channel: ChannelId,
    pub(crate) people_of: Option<NotificationPolicyId>,
}

impl Lane {
    pub(crate) fn of(d: &Delivery) -> Self {
        Self { channel: d.channel_id, people_of: d.recipients.as_ref().and(d.policy_id) }
    }
}

/// Why a delivery is suppressed, for the delivery history. The silence's
/// end is not repeated here: it can move, and `silence_id` leads to it.
pub(crate) fn silenced_detail(s: &Silence) -> String {
    format!("silenced: {}", s.reason.chars().take(200).collect::<String>())
}

/// What one attempt sends.
#[derive(Debug)]
pub(crate) enum Message {
    Http(Outbound),
    Mail(OutboundMail),
}

/// Whether a stored password may be kept for `new` settings with user `u`:
/// only for the same server, port, TLS mode and user, so a changed host
/// never receives the stored password.
#[must_use]
pub fn same_server(old: &EmailSettings, new: &EmailSettings, u: &str) -> bool {
    old.password_set
        && old.smtp_host == new.smtp_host
        && old.smtp_port == new.smtp_port
        && old.tls == new.tls
        && old.username.as_deref() == Some(u)
}

/// An email channel's SMTP server, ready to send to.
pub(crate) struct Smtp<'a> {
    pub(crate) settings: &'a EmailSettings,
    pub(crate) host: String,
    pub(crate) password: Option<String>,
}

/// Why a request could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) class: FailureClass,
    pub(crate) retry: bool,
}

impl Refusal {
    pub(crate) const fn fatal(class: FailureClass) -> Self {
        Self { class, retry: false }
    }
}

/// Whether a policy wants an alarm.
#[must_use]
pub fn policy_matches(p: &NotificationPolicy, alarm: &Alarm) -> bool {
    p.enabled
        && p.workspace_id == alarm.workspace_id
        && alarm.severity >= p.min_severity
        && (p.rules.is_empty() || p.rules.contains(&alarm.rule_id))
        && p.scope.as_ref().is_none_or(|s| in_scope(s, &alarm.resource))
}

/// Statuses worth another attempt: the receiver was busy or briefly broken.
/// Every other status outside 2xx says the request itself is refused, and
/// sending it again would not change the answer.
#[must_use]
pub const fn retryable_status(status: u16) -> bool {
    matches!(status, 408 | 425 | 429) || (status >= 500 && status <= 599)
}

/// SMTP replies worth another attempt: 4xx says "not now" (greylisting, a
/// full mailbox, a busy server); 5xx says no.
#[must_use]
pub const fn retryable_smtp(code: u16) -> bool {
    code >= 400 && code <= 499
}

pub(crate) const fn retryable_failure(class: FailureClass) -> bool {
    // A blocked target, an unusable configuration or a missing secret needs
    // a person, not another try.
    matches!(class, FailureClass::Timeout | FailureClass::Connect | FailureClass::Tls)
}

/// The wait before the next attempt, after `attempts` attempts: between half
/// of the backoff ceiling and all of it. The spread comes from the
/// delivery's id, so deliveries that failed together do not retry together
/// and a test can predict the time.
#[must_use]
pub fn retry_delay(retry: Backoff, attempts: u32, id: DeliveryId) -> Duration {
    let bytes = id.0.as_bytes();
    let spread = f64::from(u16::from_be_bytes([bytes[14], bytes[15]])) / 65_536.0;
    let ceiling = retry.ceiling(attempts.saturating_sub(1));

    ceiling / 2 + (ceiling / 2).mul_f64(spread)
}

pub(crate) fn clean_name(name: &str) -> DomainResult<String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) {
        return Err(DomainError::Invalid(format!("name: 1 to {MAX_NAME} characters, without control characters")));
    }

    Ok(n.to_owned())
}

pub(crate) fn ms(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}
