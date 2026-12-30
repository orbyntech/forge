//! What an email notification says (#11, D-113, D-354): one [`Story`] in
//! plain words, written as a subject, a plain-text body and a designed HTML
//! part ([`html`], D-119).
//!
//! It is built from the same [`Payload`] as the other channel kinds, and
//! from a [`Background`] only emails show.
//!
//! Values that come from rules and nodes (titles, names, observed states)
//! are made one line, bounded, stripped of invisible and direction-changing
//! characters, and kept from turning into links. The only links are the
//! console's. Nothing from the vault and no SMTP setting is ever part of a
//! message.

use forge_core::notifications::DeliveryEvent;

pub use forge_core::mail::mail_plain;

use super::background::Background;
use super::payload::Payload;

pub mod html;
pub mod icons;

mod plain;
mod plot;
mod story;
mod words;

pub use html::{MARK_CID, letter};
pub use icons::Icon;
pub use story::{Story, Why, story};

use self::words::line;

/// A written email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub subject: String,
    /// Plain text.
    pub body: String,
    pub html: String,
    /// The icons `html` shows.
    pub icons: Vec<Icon>,
}

/// The marker of an event in the subject: `FIRING`, `REMINDER`, `RESOLVED`,
/// `ENDED` or `TEST`.
#[must_use]
pub const fn marker(event: DeliveryEvent) -> &'static str {
    match event {
        DeliveryEvent::Fired => "FIRING",
        DeliveryEvent::Reminder => "REMINDER",
        DeliveryEvent::Resolved => "RESOLVED",
        DeliveryEvent::Ended => "ENDED",
        DeliveryEvent::Test => "TEST",
    }
}

/// The subject: `[FIRING] shop-web has stopped on lab-a`, after the
/// channel's prefix, with ` (after silence)` when a silence held the news
/// back.
fn subject(p: &Payload, s: &Story, prefix: Option<&str>) -> String {
    let mut out = String::new();

    if let Some(pre) = prefix.map(mail_plain).filter(|x| !x.trim().is_empty()) {
        out.push_str(pre.trim());
        out.push(' ');
    }

    out.push_str(&format!("[{}] {}", marker(p.event.kind), line(&s.subject)));

    if p.after_silence.is_some() {
        out.push_str(" (after silence)");
    }

    out
}

/// Writes the email of a delivery. `prefix` is the channel's.
#[must_use]
pub fn write(p: &Payload, bg: &Background, prefix: Option<&str>, why: Why<'_>) -> Written {
    let s = story(p, bg, why);

    let ids = match &p.alarm {
        Some(a) => format!("Alarm {}, delivery {}", a.id, p.delivery_id),
        None => format!("Delivery {}", p.delivery_id),
    };

    let html = html::html(&s, why.brand);

    Written {
        subject: subject(p, &s, prefix),
        body: plain::plain(&s, why.brand.short(), &ids),
        icons: Icon::used_in(&html),
        html,
    }
}

#[cfg(test)]
mod tests;
