//! The system email (#57): the SMTP server Forge sends mail about people's
//! own accounts through (password reset links and "your password was
//! changed" notices), apart from alerting. Other account mail can use it
//! later.
//!
//! The settings are set in the console (**Settings → System email**), with
//! `forge settings system-email` or on the server host with
//! `forge-server system-email`. They are kept in one instance setting,
//! [`SETTING_KEY`], as JSON, with the SMTP password sealed by the server's
//! envelope key: one write changes both, so they never disagree. The same
//! checks as an email notification channel apply (target rules, TLS, no
//! password without TLS), and they apply again on every send. A running
//! server reads the setting on each send, so a change from the CLI applies
//! at once.

use std::sync::Arc;
use std::time::Duration;

use forge_core::mail::{DirectMail, DirectMailer, EmailInput, SendOutcome, mail_plain, same_server};
use forge_core::mail_brand::{MailBrand, MailBranding};
use forge_core::notifications::{EmailSettings, SmtpTls};
use forge_core::ports::SettingsRepository;
use forge_core::shown_time::ShownTime;
use forge_core::{DomainError, DomainResult, Timestamp, UserId};
use forge_secrets::Envelope;
use serde::{Deserialize, Serialize};

use crate::once_per_window::OncePerWindow;

/// The instance setting that holds the system email settings.
pub const SETTING_KEY: &str = "email.system_smtp";
/// Audit action of changing the system email settings.
pub const AUDIT_UPDATE: &str = "server.system_email.update";
/// Audit action of clearing them.
pub const AUDIT_CLEAR: &str = "server.system_email.clear";
/// Audit action of a test message.
pub const AUDIT_TEST: &str = "server.system_email.test";

/// The envelope's associated data for the SMTP password.
const PASSWORD_AAD: &str = "system-email:smtp-password";

/// Whether system email can be sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SystemEmailStatus {
    /// No SMTP server is set.
    #[default]
    NotSet,
    /// Mail can be sent.
    Ready,
}

/// The system email settings as people see them. The password is never
/// returned.
#[derive(Debug, Clone, Default, Serialize, schemars::JsonSchema)]
pub struct SystemEmailView {
    pub status: SystemEmailStatus,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<u16>,
    /// `starttls`, `tls` or `none`.
    pub tls: Option<String>,
    pub username: Option<String>,
    /// Whether a password is stored.
    pub password_set: bool,
    /// The sender (`forge@example.com` or `Forge <forge@example.com>`).
    pub from: Option<String>,
    pub subject_prefix: Option<String>,
}

/// The system email settings as a person writes them.
#[derive(Clone, PartialEq, Eq, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SystemEmailInput {
    /// SMTP server host name or IP address; the same address rules as an
    /// email notification channel apply.
    pub smtp_host: String,
    /// Default: 587 for `starttls`, 465 for `tls`, 25 for `none`.
    #[serde(default)]
    pub smtp_port: Option<u16>,
    /// `starttls` (default), `tls` (implicit TLS) or `none` (only where the
    /// operator allows unencrypted targets, and never with a user name).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub tls: SmtpTls,
    /// SMTP user name; leave it out to send without authentication.
    #[serde(default)]
    pub username: Option<String>,
    /// SMTP password: required with a new user name and when the host, port
    /// or TLS mode changes; leave it out to keep the stored one for the same
    /// server and user. Never returned.
    #[serde(default)]
    pub password: Option<String>,
    /// Sender: `forge@example.com` or `Forge <forge@example.com>`.
    pub from: String,
    /// Put before every subject, up to 40 characters (`[forge]`).
    #[serde(default)]
    pub subject_prefix: Option<String>,
}

impl std::fmt::Debug for SystemEmailInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemEmailInput")
            .field("smtp_host", &self.smtp_host)
            .field("tls", &self.tls)
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .finish_non_exhaustive()
    }
}

/// What the setting stores.
#[derive(Clone, Serialize, Deserialize)]
struct Stored {
    smtp: EmailSettings,
    /// The SMTP password sealed with [`PASSWORD_AAD`]; `None` without a
    /// user name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    password_sealed: Option<String>,
}

/// Why a system email was not sent.
#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error("no system email server is set")]
    NotConfigured,
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// Test messages per person per minute (they reach a real mailbox).
const TESTS_PER_MINUTE: usize = 5;
/// The window of [`TESTS_PER_MINUTE`].
const TEST_WINDOW: Duration = Duration::from_secs(60);

/// Why a test message was not sent.
#[derive(Debug, thiserror::Error)]
pub enum TestSendError {
    /// `report` is true for the first refusal in the window, which is
    /// audited.
    #[error("too many test messages")]
    Throttled { report: bool },
    #[error(transparent)]
    Send(#[from] SendError),
}

/// Reads and changes the system email settings and sends with them.
#[derive(Debug, Clone)]
pub struct SystemEmail {
    settings: Arc<dyn SettingsRepository>,
    envelope: Envelope,
    /// Checks SMTP settings and owns the SMTP transport and target rules.
    notifier: Arc<dyn DirectMailer>,
    /// Names this installation in the messages.
    brand: Arc<dyn MailBranding>,
    /// Test-send refusals already audited in this window.
    reported: Arc<OncePerWindow>,
}

impl SystemEmail {
    /// The service over the settings store, the envelope key that seals the
    /// password, the alert notifier's SMTP checks and transport, and the
    /// name its messages carry.
    #[must_use]
    pub fn new(
        settings: Arc<dyn SettingsRepository>,
        envelope: Envelope,
        notifier: Arc<dyn DirectMailer>,
        brand: Arc<dyn MailBranding>,
    ) -> Self {
        Self { settings, envelope, notifier, brand, reported: Arc::new(OncePerWindow::new(TEST_WINDOW)) }
    }

    /// How messages name this installation.
    #[must_use]
    pub fn brand(&self) -> MailBrand {
        self.brand.mail_brand()
    }

    /// The stored settings, if any. A value that cannot be read is treated as
    /// not set, with a warning: nothing could be sent with it.
    async fn stored(&self) -> DomainResult<Option<Stored>> {
        let all = self.settings.all_settings().await?;
        let Some((_, value)) = all.into_iter().find(|(k, _)| k == SETTING_KEY) else { return Ok(None) };

        match serde_json::from_str::<Stored>(&value) {
            Ok(s) => Ok(Some(s)),
            Err(e) => {
                tracing::warn!(key = SETTING_KEY, error = %e, "ignoring system email settings that cannot be read");
                Ok(None)
            }
        }
    }

    /// The view for the console and the CLIs.
    pub async fn view(&self) -> DomainResult<SystemEmailView> {
        let Some(s) = self.stored().await? else {
            return Ok(SystemEmailView::default());
        };

        let e = s.smtp;

        Ok(SystemEmailView {
            status: SystemEmailStatus::Ready,
            smtp_host: Some(e.smtp_host),
            smtp_port: Some(e.smtp_port),
            tls: Some(e.tls.as_str().to_owned()),
            username: e.username,
            password_set: e.password_set,
            from: Some(e.from),
            subject_prefix: e.subject_prefix,
        })
    }

    /// Whether system email is set.
    pub async fn ready(&self) -> DomainResult<bool> {
        Ok(self.stored().await?.is_some())
    }

    /// Checks and stores new settings (`Invalid` with the field at fault).
    /// The stored password is kept when none is given, but only for the
    /// same server, port, TLS mode and user.
    pub async fn set(&self, input: &SystemEmailInput, now: Timestamp) -> DomainResult<()> {
        let checked = self.notifier.check_smtp(&EmailInput {
            smtp_host: input.smtp_host.clone(),
            smtp_port: input.smtp_port,
            tls: input.tls,
            username: input.username.clone(),
            password: input.password.clone(),
            from: input.from.clone(),
            to: Vec::new(),
            subject_prefix: input.subject_prefix.clone(),
        })?;

        let password_sealed = match (&input.password, checked.username.as_deref()) {
            (_, None) => None,
            (Some(p), Some(_)) => Some(self.envelope.seal(p.as_bytes(), PASSWORD_AAD).map_err(DomainError::internal)?),
            (None, Some(u)) => match self.stored().await? {
                Some(old) if same_server(&old.smtp, &checked, u) && old.password_sealed.is_some() => {
                    old.password_sealed
                }
                _ => {
                    return Err(DomainError::Invalid(
                        "password: required with a new username, or when the SMTP host, port or TLS mode changes"
                            .into(),
                    ));
                }
            },
        };

        let value = serde_json::to_string(&Stored { smtp: checked, password_sealed }).map_err(DomainError::internal)?;

        self.settings.put_setting(SETTING_KEY, &value, now).await
    }

    /// Clears the settings: no system email is sent.
    pub async fn clear(&self) -> DomainResult<()> {
        self.settings.delete_setting(SETTING_KEY).await
    }

    /// Sends one email with the system email settings, now, once.
    pub async fn send(&self, mail: &DirectMail) -> Result<SendOutcome, SendError> {
        let s = self.stored().await?.ok_or(SendError::NotConfigured)?;

        let password = match &s.password_sealed {
            None => None,
            Some(sealed) => match self.envelope.open(sealed, PASSWORD_AAD) {
                Ok(p) => Some(String::from_utf8(p).map_err(DomainError::internal)?),
                Err(e) => {
                    tracing::warn!(error = %e, "the system email password cannot be opened");
                    return Ok(SendOutcome::Failed(forge_core::notifications::FailureClass::Secret));
                }
            },
        };

        Ok(self.notifier.send_direct(&s.smtp, password, mail).await)
    }

    /// Sends a test message from `sender` to `to`, naming the server at
    /// `server`, at most [`TESTS_PER_MINUTE`] per person per minute. `allow`
    /// is the shared limiter: it counts one hit for a key and says whether it
    /// fits the limit in the window.
    pub async fn send_test(
        &self,
        sender: UserId,
        to: &str,
        server: &str,
        now: Timestamp,
        times: &dyn ShownTime,
        allow: impl FnOnce(&str, usize, Duration) -> bool,
    ) -> Result<SendOutcome, TestSendError> {
        let key = format!("system-email-test:{sender}");
        if !allow(&key, TESTS_PER_MINUTE, TEST_WINDOW) {
            return Err(TestSendError::Throttled { report: self.reported.first(&key, now) });
        }

        // Allowed again: the next time the limit trips is reported.
        self.reported.forget(&key);

        let brand = self.brand();
        let mail = DirectMail {
            to: to.to_owned(),
            subject: format!("[TEST] System email from {}", mail_plain(&brand.name)),
            body: format!(
                "This is a test of the system email of the {} server {}.\n\n\
                 {} sends password reset links and account notices this way.\n\n\
                 Sent at: {}\n",
                mail_plain(&brand.name),
                mail_plain(server),
                mail_plain(brand.short()),
                times.show(now),
            ),
            action: None,
        };

        Ok(self.send(&mail).await?)
    }
}
