//! Email outside alert delivery (#57): one message to one person through an
//! SMTP server, such as a password reset link sent with the server's system
//! email settings.
//!
//! The same checks as an alert email apply (target rules, TLS, never a
//! password without TLS), but nothing is recorded as a delivery and nothing
//! is retried: the caller decides what a failure means.

use async_trait::async_trait;
use forge_core::mail::DirectMailer;
pub use forge_core::mail::{DirectMail, accepted};
use forge_core::notifications::{EmailSettings, FailureClass};
use forge_core::{DeliveryId, DomainResult};

use super::email::{letter, mail_plain};
use super::{EmailInput, Notifier, OutboundMail, SendOutcome};

impl Notifier {
    /// Sends `mail` once, now, with `smtp` (server, sender and subject
    /// prefix; its recipients are not used) and its opened `password`.
    pub async fn send_direct(&self, smtp: &EmailSettings, password: Option<String>, mail: &DirectMail) -> SendOutcome {
        let host = match self.smtp_host(smtp) {
            Ok(h) => h,
            Err(class) => return SendOutcome::Failed(class),
        };

        if smtp.username.is_some() && password.as_deref().is_none_or(str::is_empty) {
            return SendOutcome::Failed(FailureClass::Secret);
        }

        let Ok(to) = self.mail.mailbox(&mail.to) else { return SendOutcome::Failed(FailureClass::Config) };

        let subject = match smtp.subject_prefix.as_deref().map(mail_plain) {
            Some(p) if !p.trim().is_empty() => format!("{} {}", p.trim(), mail.subject),
            _ => mail.subject.clone(),
        };

        let brand = self.brand.mail_brand();

        let out = OutboundMail {
            host,
            port: smtp.smtp_port,
            tls: smtp.tls,
            username: smtp.username.clone(),
            password: password.filter(|_| smtp.username.is_some()),
            from: smtp.from.clone(),
            to: vec![to],
            bcc: Vec::new(),
            subject,
            body: mail.body.clone(),
            html: Some(letter(mail, &brand)),
            icons: Vec::new(),
            mark: brand.mark,
            delivery_id: DeliveryId::new(),
            at: self.clock.now(),
        };

        self.mail.send(&out).await
    }
}

#[async_trait]
impl DirectMailer for Notifier {
    fn check_smtp(&self, input: &EmailInput) -> DomainResult<EmailSettings> {
        Notifier::check_smtp(self, input)
    }

    async fn send_direct(&self, smtp: &EmailSettings, password: Option<String>, mail: &DirectMail) -> SendOutcome {
        Notifier::send_direct(self, smtp, password, mail).await
    }
}
