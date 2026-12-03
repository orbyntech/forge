//! What a send hands to a receiver and the ports that carry it.

use async_trait::async_trait;
use forge_core::notifications::FailureClass;
use forge_core::notifications::SmtpTls;
use forge_core::{ChannelId, DeliveryId, DomainResult, EntityRef, Timestamp, VaultItemId, WorkspaceId};

/// One HTTP request to a receiver.
#[derive(Clone, PartialEq, Eq)]
pub struct Outbound {
    pub url: url::Url,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl std::fmt::Debug for Outbound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The URL's path can carry a token and a header carries the
        // signature: neither is printed.
        f.debug_struct("Outbound")
            .field("host", &self.url.host_str())
            .field("bytes", &self.body.len())
            .finish_non_exhaustive()
    }
}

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

/// Sends requests. The implementation enforces the target rules on the
/// addresses it connects to, follows no redirect, verifies TLS, and bounds
/// time and the answer it reads.
#[async_trait]
pub trait Transport: Send + Sync + std::fmt::Debug {
    /// Sends one request.
    async fn send(&self, request: &Outbound) -> SendOutcome;
}

/// One email to an SMTP server (D-113).
#[derive(Clone, PartialEq, Eq)]
pub struct OutboundMail {
    /// Checked against the target rules; the transport checks every address
    /// it resolves to again before it connects.
    pub host: String,
    pub port: u16,
    pub tls: SmtpTls,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: String,
    pub to: Vec<String>,
    /// Blind copies: a policy's people (D-117) do not see each other's
    /// addresses.
    pub bcc: Vec<String>,
    pub subject: String,
    /// Plain text.
    pub body: String,
    /// The same message as HTML (D-119); sent with `body` as
    /// `multipart/alternative`.
    pub html: Option<String>,
    /// The same on every retry; the transport makes it the `Message-ID`, so
    /// a mailbox can drop a repeat.
    pub delivery_id: DeliveryId,
    /// When the message is written (its `Date`), from the clock.
    pub at: Timestamp,
}

impl std::fmt::Debug for OutboundMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the password; recipients are not secret but stay out of logs.
        f.debug_struct("OutboundMail")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("recipients", &(self.to.len() + self.bcc.len()))
            .finish_non_exhaustive()
    }
}

/// Sends email. The implementation enforces the target rules on every
/// address it connects to, requires the TLS mode it is given, verifies
/// certificates and bounds the time of a send.
#[async_trait]
pub trait MailTransport: Send + Sync + std::fmt::Debug {
    /// Checks one address (`ops@example.com` or `Ops <ops@example.com>`)
    /// and returns it as it is sent. `Invalid` when it is not one.
    fn mailbox(&self, raw: &str) -> DomainResult<String>;
    /// Sends one mail.
    async fn send(&self, mail: &OutboundMail) -> SendOutcome;
}

/// Sealing of channel URLs and access to signing secrets (the vault).
#[async_trait]
pub trait ChannelSecrets: Send + Sync + std::fmt::Debug {
    /// Seals a URL so it can only be opened for this channel.
    fn seal_url(&self, channel: ChannelId, url: &str) -> DomainResult<String>;
    /// Opens a URL sealed for this channel.
    fn open_url(&self, channel: ChannelId, sealed: &str) -> DomainResult<String>;
    /// The signing secret behind a vault item of this workspace.
    /// `NotFound` when the item is gone or belongs to another workspace.
    async fn signing_secret(&self, workspace: WorkspaceId, item: VaultItemId) -> DomainResult<Vec<u8>>;
}

/// Display names of resources, for messages people read.
#[async_trait]
pub trait ResourceNames: Send + Sync + std::fmt::Debug {
    /// The display name of `resource`, if it has one.
    async fn name(&self, resource: &EntityRef) -> Option<String>;
}
