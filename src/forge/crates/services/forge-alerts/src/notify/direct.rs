//! Email outside alert delivery (#57): one message to one person through an
//! email channel's SMTP server, such as a password reset link sent through
//! the server's system email channel.
//!
//! The same checks as an alert email apply (target rules, TLS, the sealed
//! password), but nothing is recorded as a delivery and nothing is retried:
//! the caller decides what a failure means.

use forge_core::DeliveryId;
use forge_core::notifications::{Channel, ChannelKind, FailureClass};

use super::email::mail_plain;
use super::{Notifier, OutboundMail, SendOutcome};

/// One plain-text email to one person.
#[derive(Clone, PartialEq, Eq)]
pub struct DirectMail {
    pub to: String,
    pub subject: String,
    /// Plain text. It may carry a secret (a reset link), so it is never
    /// printed.
    pub body: String,
}

impl std::fmt::Debug for DirectMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectMail").field("subject", &self.subject).finish_non_exhaustive()
    }
}

impl Notifier {
    /// Sends `mail` once, now, through the email channel `channel` (its
    /// SMTP server, sender and subject prefix; not its recipients). A
    /// channel that is not an email channel or is turned off sends nothing
    /// (`Failed(Config)`).
    pub async fn send_direct(&self, channel: &Channel, mail: &DirectMail) -> SendOutcome {
        if channel.kind != ChannelKind::Email || !channel.enabled {
            return SendOutcome::Failed(FailureClass::Config);
        }

        let smtp = match self.smtp(channel) {
            Ok(s) => s,
            Err(r) => return SendOutcome::Failed(r.class),
        };

        let Ok(to) = self.mail.mailbox(&mail.to) else { return SendOutcome::Failed(FailureClass::Config) };

        let subject = match smtp.settings.subject_prefix.as_deref().map(mail_plain) {
            Some(p) if !p.trim().is_empty() => format!("{} {}", p.trim(), mail.subject),
            _ => mail.subject.clone(),
        };

        let out = OutboundMail {
            host: smtp.host,
            port: smtp.settings.smtp_port,
            tls: smtp.settings.tls,
            username: smtp.settings.username.clone(),
            password: smtp.password,
            from: smtp.settings.from.clone(),
            to: vec![to],
            bcc: Vec::new(),
            subject,
            body: mail.body.clone(),
            html: None,
            delivery_id: DeliveryId::new(),
            at: self.clock.now(),
        };

        self.mail.send(&out).await
    }
}

/// Whether an outcome means the SMTP server took the message.
#[must_use]
pub const fn accepted(outcome: SendOutcome) -> bool {
    matches!(outcome, SendOutcome::Smtp(200..=299))
}
