//! The HTML part of an email outside alert delivery, such as a password
//! reset link: the same words as its plain text, in the same frame as the
//! alert emails.

use std::fmt::Write as _;

use forge_core::mail::DirectMail;
use forge_core::mail_brand::MailBrand;

use super::super::story::Tone;
use super::parts::button;
use super::{ACCENT, FG, Hero, MUTED, T, e, escape, page};

/// The HTML of `mail`: a paragraph for each block of its text.
#[must_use]
pub fn letter(mail: &DirectMail, brand: &MailBrand) -> String {
    let mut out = String::with_capacity(2 * 1024);

    for block in mail.body.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
        match &mail.action {
            Some(a) if a.url == block => {
                let url = escape(block);
                let _ = write!(
                    out,
                    "<table {T} style=\"margin:20px 0 8px;\"><tr>{}</tr></table>\
                     <p style=\"margin:0 0 16px;font-size:12px;line-height:18px;color:{MUTED};word-break:break-all;\">\
                     <a href=\"{url}\" style=\"color:{ACCENT};\">{url}</a></p>",
                    button(block, a.label, true)
                );
            }
            _ => {
                let _ = write!(
                    out,
                    "<p style=\"margin:0 0 12px;font-size:15px;line-height:23px;color:{FG};\">{}</p>",
                    escape(block).replace('\n', "<br>")
                );
            }
        }
    }

    let hero = Hero { tone: Tone::Blue, pill: "", icon: None, headline: &mail.subject, sub: "" };

    page(&hero, "", &out, &format!("<strong style=\"color:{FG};\">{}</strong>", e(&brand.name)), brand)
}
