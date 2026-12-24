//! Email sent outside alert delivery (#57): the types and the port that
//! the system email settings and password recovery use, implemented by the
//! alert notifier (`forge-alerts`), which checks SMTP settings and delivers
//! through the same target rules as an alert email.

use async_trait::async_trait;

use crate::DomainResult;
use crate::notifications::{EmailSettings, FailureClass, SmtpTls};

/// What a send attempt came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    /// The receiver answered with this status.
    Status(u16),
    /// The SMTP server's last reply: 2xx accepted the message; 4xx is a
    /// transient refusal, 5xx a permanent one.
    Smtp(u16),
    /// No usable answer.
    Failed(FailureClass),
}

/// Whether an outcome means the SMTP server took the message.
#[must_use]
pub const fn accepted(outcome: SendOutcome) -> bool {
    matches!(outcome, SendOutcome::Smtp(200..=299))
}

/// The one thing a message asks its reader to do.
#[derive(Clone, PartialEq, Eq)]
pub struct MailAction {
    /// On the button.
    pub label: &'static str,
    /// May carry a secret (a reset link).
    pub url: String,
}

impl std::fmt::Debug for MailAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailAction").field("label", &self.label).finish_non_exhaustive()
    }
}

/// One email to one person.
#[derive(Clone, PartialEq, Eq)]
pub struct DirectMail {
    pub to: String,
    pub subject: String,
    /// Plain text. It may carry a secret (a reset link), so it is never
    /// printed.
    pub body: String,
    /// A link in `body`, on a line of its own, that the HTML part shows as a
    /// button.
    pub action: Option<MailAction>,
}

impl std::fmt::Debug for DirectMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DirectMail").field("subject", &self.subject).finish_non_exhaustive()
    }
}

/// Tells the platform administrators about a problem of the server itself.
#[async_trait]
pub trait AdminNotifier: Send + Sync + std::fmt::Debug {
    /// Best effort: without system email nobody is told, and a failure is
    /// logged.
    async fn notify_admins(&self, subject: &str, body: &str);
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

/// Longest interpolated value, in characters.
const MAX_FIELD: usize = 200;

/// One line, bounded, nothing invisible, no `scheme://` a mail client would
/// turn into a link. Unlike the Slack text, nothing is escaped: the body is
/// plain text.
#[must_use]
pub fn mail_plain(value: &str) -> String {
    let out: String = value.chars().filter(|c| !invisible(*c)).take(MAX_FIELD).collect();
    out.replace("://", ":\u{200b}//")
}

/// Characters that change how text is laid out or read without showing:
/// control characters, line and paragraph separators, bidirectional
/// overrides and isolates, zero-width and other format characters. With
/// them a name could reorder or hide part of a message.
pub fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00ad}'
                | '\u{061c}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
        )
}

/// Checks SMTP settings and sends one email now, without recording a
/// delivery or retrying. Implemented by the alert notifier.
#[async_trait]
pub trait DirectMailer: Send + Sync + std::fmt::Debug {
    /// Checks the SMTP part of settings as a person wrote them (server,
    /// port, TLS mode, user name, password shape, sender and subject
    /// prefix); the recipients come back empty.
    fn check_smtp(&self, input: &EmailInput) -> DomainResult<EmailSettings>;

    /// Sends `mail` once, now, with `smtp` and its opened `password`.
    async fn send_direct(&self, smtp: &EmailSettings, password: Option<String>, mail: &DirectMail) -> SendOutcome;
}
