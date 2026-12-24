//! The name and picture emails carry: Forge's own, or the ones an
//! administrator set for the console (D-305).

use std::borrow::Cow;

/// Forge's own name.
pub const FORGE_NAME: &str = "Orbyn Forge";

/// A picture every mail client shows: PNG, JPEG or GIF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailLogo {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The picture next to the name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailMark {
    /// Forge's own, which the mail transport has.
    Forge,
    Own(MailLogo),
    /// There is a logo, but none that mail clients show.
    None,
}

/// How emails name and show this installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailBrand {
    pub name: Cow<'static, str>,
    pub mark: MailMark,
}

impl MailBrand {
    /// Forge's own.
    pub const FORGE: Self = Self { name: Cow::Borrowed(FORGE_NAME), mark: MailMark::Forge };

    /// The name within a sentence: `Forge`, or the administrator's.
    #[must_use]
    pub fn short(&self) -> &str {
        if self.name == FORGE_NAME { "Forge" } else { &self.name }
    }
}

/// The brand in effect. Read for each message, so a change needs no restart.
pub trait MailBranding: Send + Sync + std::fmt::Debug {
    fn mail_brand(&self) -> MailBrand;
}

/// A brand that does not change.
impl MailBranding for MailBrand {
    fn mail_brand(&self) -> MailBrand {
        self.clone()
    }
}
