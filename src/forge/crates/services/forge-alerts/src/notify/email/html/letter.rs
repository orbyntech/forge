//! The HTML part of an email outside alert delivery, such as a password
//! reset link: the same words as its plain text, under the same bar.

use std::fmt::Write as _;

use forge_core::mail::DirectMail;
use forge_core::mail_brand::MailBrand;

use super::{ACCENT, FG, FONT, LINE, MUTED, button, escape, head, v};

/// The HTML of `mail`: a paragraph for each block of its text.
#[must_use]
pub fn letter(mail: &DirectMail, brand: &MailBrand) -> String {
    let mut out = String::with_capacity(4 * 1024);
    let title = escape(&mail.subject);
    head(&mut out, &title, "", brand);
    let _ = write!(
        out,
        "<tr><td style=\"padding:24px;font-family:{FONT};font-size:15px;line-height:22px;color:{FG};\">\
         <h1 style=\"margin:0 0 12px;font-size:20px;line-height:26px;\">{title}</h1>"
    );

    for block in mail.body.split("\n\n").map(str::trim).filter(|b| !b.is_empty()) {
        match &mail.action {
            Some(a) if a.url == block => {
                button(&mut out, block, &escape(a.label));
                let url = escape(block);
                let _ = write!(
                    out,
                    "<p style=\"margin:0 0 16px;font-size:12px;line-height:18px;color:{MUTED};word-break:break-all;\">\
                     <a href=\"{url}\" style=\"color:{ACCENT};\">{url}</a></p>"
                );
            }
            _ => {
                let _ = write!(out, "<p style=\"margin:0 0 12px;\">{}</p>", escape(block).replace('\n', "<br>"));
            }
        }
    }

    let _ = write!(
        out,
        "</td></tr><tr><td style=\"padding:14px 24px;border-top:1px solid {LINE};font-family:{FONT};font-size:12px;color:{MUTED};\">\
         <strong style=\"color:{FG};\">{}</strong></td></tr></table></td></tr></table></body></html>",
        v(&brand.name)
    );

    out
}
