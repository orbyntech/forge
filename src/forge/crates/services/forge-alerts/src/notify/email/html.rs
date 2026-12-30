//! The HTML part of an alert email (D-119, D-354): one table-laid-out page
//! with inline styles only, so Gmail, Outlook and Apple Mail show it the
//! same way. Pictures are table cells and attached PNG icons; every gradient
//! has a plain colour under it.
//!
//! Every text goes through [`e`] (one line, nothing invisible, no bare
//! `scheme://`, HTML-escaped) on the way out; the only `href`s are the
//! console's own. There are no remote images, no scripts and no tracking:
//! the transport attaches the brand mark under [`MARK_CID`] and the icons
//! under their own ids.

mod letter;
mod parts;
mod pictures;

use std::fmt::Write as _;

use forge_core::mail_brand::{MailBrand, MailMark};

pub use self::letter::letter;

use self::parts::{actions, facts, note, small_print, todo};
use self::pictures::picture;
use super::icons::Icon;
use super::story::{Story, Tone};
use super::words::{Bit, Text, line, name};

/// The `Content-ID` of the brand mark the transport attaches; the HTML
/// shows it as `cid:` + this.
pub const MARK_CID: &str = "forge-mark@orbyn-forge";

const FG: &str = "#172b45";
const MUTED: &str = "#5f7590";
const LINE: &str = "#dfe8ef";
const PAGE: &str = "#eaf1f6";
const PANEL: &str = "#f7fafc";
const ACCENT: &str = "#1f6fc4";
const FONT: &str = "-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";
/// Attributes of every layout table.
const T: &str = "role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\"";

/// The shades of a [`Tone`].
struct Shades {
    /// White text on it is readable (4.5:1).
    main: &'static str,
    dark: &'static str,
    /// Behind dark text.
    tint: &'static str,
    /// Text on `main` that stays in the background.
    soft: &'static str,
}

const fn shades(t: Tone) -> Shades {
    let (main, dark, tint, soft) = match t {
        Tone::Red => ("#c63d4f", "#8e2140", "#fdeef0", "#ffd9de"),
        Tone::Orange => ("#b84a14", "#7a2c08", "#fdf0e8", "#ffe0cf"),
        Tone::Amber => ("#a1620b", "#7d4708", "#fcf3e3", "#ffe6bf"),
        Tone::Blue => ("#1f6fc4", "#134a87", "#e8f1fb", "#d3e6fb"),
        Tone::Green => ("#137a56", "#0c5b52", "#e6f5ef", "#c9f0e0"),
        Tone::Grey => ("#4d6079", "#2c3b50", "#eef2f6", "#d5deea"),
        Tone::Violet => ("#6a45c4", "#3f2a8c", "#f1ecfb", "#ded2ff"),
    };

    Shades { main, dark, tint, soft }
}

/// Escapes text for HTML element content and quoted attribute values.
#[must_use]
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());

    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }

    out
}

/// Any text, made safe for plain text and then for HTML.
fn e(value: &str) -> String {
    escape(&line(value))
}

/// A text with its bold and code parts.
fn rich(t: &Text) -> String {
    t.0.iter()
        .map(|b| match b {
            Bit::Plain(s) => e(s),
            Bit::Bold(s) => format!("<b>{}</b>", e(s)),
            Bit::Code(s) => format!(
                "<span style=\"font-family:Consolas,Menlo,monospace;font-size:13px;background:#eef3f7;border-radius:4px;padding:1px 5px;\">{}</span>",
                e(s)
            ),
        })
        .collect()
}

fn icon(i: Icon, size: u8) -> String {
    format!(
        "<img src=\"cid:{}\" width=\"{size}\" height=\"{size}\" alt=\"\" style=\"display:inline-block;border:0;vertical-align:middle;\">",
        i.cid()
    )
}

fn link(href: &str, label: &str) -> String {
    format!("<a href=\"{}\" style=\"color:{ACCENT};text-decoration:underline;\">{}</a>", escape(href), e(label))
}

fn heading(title: &str, hint: &str) -> String {
    let hint = if hint.is_empty() {
        String::new()
    } else {
        format!(" <span style=\"font-weight:400;font-size:12.5px;color:{MUTED};\">{}</span>", e(hint))
    };

    format!(
        "<div style=\"margin:0 0 10px;font-size:15px;line-height:21px;font-weight:700;color:{FG};\">{}{hint}</div>",
        e(title)
    )
}

/// The picture and the name at the top.
fn masthead(brand: &MailBrand) -> String {
    let img = |style: &str| {
        format!(
            "<td width=\"32\" style=\"vertical-align:middle;\"><img src=\"cid:{MARK_CID}\" width=\"22\" height=\"22\" alt=\"\" style=\"display:block;border:0;border-radius:6px;{style}\"></td>"
        )
    };

    let mark = match &brand.mark {
        MailMark::Forge => img(""),
        // On white: a logo made for a light page may not show on the colour.
        MailMark::Own(_) => img("background:#ffffff;padding:2px;object-fit:contain;"),
        MailMark::None => String::new(),
    };

    format!(
        "{mark}<td style=\"vertical-align:middle;font-size:13px;font-weight:600;color:#ffffff;\">{}</td>",
        e(&name(&brand.name))
    )
}

/// What a page shows at the top.
struct Hero<'a> {
    tone: Tone,
    pill: &'a str,
    icon: Option<Icon>,
    headline: &'a str,
    sub: &'a str,
}

/// A whole page: the coloured top, the `body` and the `foot`.
fn page(hero: &Hero<'_>, preheader: &str, body: &str, foot: &str, brand: &MailBrand) -> String {
    let c = shades(hero.tone);
    let title = e(hero.headline);

    let pill = if hero.pill.is_empty() {
        String::new()
    } else {
        format!(
            "<td align=\"right\" style=\"vertical-align:middle;\"><span style=\"display:inline-block;padding:3px 11px;border-radius:12px;background:#ffffff;color:{};font-size:12px;line-height:18px;font-weight:800;\">{}</span></td>",
            c.main,
            e(hero.pill)
        )
    };

    let round = hero.icon.map_or_else(String::new, |i| {
        format!(
            "<td width=\"60\" style=\"vertical-align:top;padding-right:16px;\"><table {T}><tr><td align=\"center\" width=\"56\" height=\"56\" style=\"width:56px;height:56px;border-radius:30px;background:{};border:2px solid {};\">{}</td></tr></table></td>",
            c.dark,
            c.soft,
            icon(i, 28)
        )
    });

    let sub = if hero.sub.is_empty() {
        String::new()
    } else {
        format!("<div style=\"margin-top:5px;font-size:14px;line-height:20px;color:{};\">{}</div>", c.soft, e(hero.sub))
    };

    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"color-scheme\" content=\"light\"><meta name=\"supported-color-schemes\" content=\"light\">\
         <title>{title}</title></head>\
         <body style=\"margin:0;padding:0;background:{PAGE};\">\
         <div style=\"display:none;max-height:0;overflow:hidden;opacity:0;\">{preheader}</div>\
         <table {T} width=\"100%\" style=\"background:{PAGE};\"><tr><td align=\"center\" style=\"padding:24px 10px;\">\
         <table {T} width=\"600\" style=\"width:100%;max-width:600px;background:#ffffff;border-radius:16px;font-family:{FONT};color:{FG};\">\
         <tr><td style=\"background:{main};background-image:linear-gradient(135deg,{main},{dark});border-radius:16px 16px 0 0;padding:18px 26px 24px;\">\
         <table {T} width=\"100%\"><tr>{mast}{pill}</tr></table>\
         <table {T} width=\"100%\" style=\"margin-top:20px;\"><tr>{round}\
         <td style=\"vertical-align:middle;\"><div style=\"font-size:23px;line-height:29px;font-weight:800;color:#ffffff;word-break:break-word;\">{title}</div>{sub}</td></tr></table></td></tr>\
         <tr><td style=\"padding:22px 26px 24px;\">{body}</td></tr>\
         <tr><td style=\"padding:14px 26px 18px;border-top:1px solid {LINE};font-size:12px;line-height:18px;color:{MUTED};\">{foot}</td></tr>\
         </table></td></tr></table></body></html>",
        preheader = e(preheader),
        main = c.main,
        dark = c.dark,
        mast = masthead(brand),
    )
}

/// The HTML body of an alert email.
#[must_use]
pub fn html(s: &Story, brand: &MailBrand) -> String {
    let c = shades(s.tone);
    let mut body =
        format!("<p style=\"margin:0 0 18px;font-size:15px;line-height:23px;color:{FG};\">{}</p>", rich(&s.meaning));

    if let Some(n) = &s.note {
        body.push_str(&note(n));
    }

    for p in &s.pictures {
        let _ = write!(
            body,
            "{}<table {T} width=\"100%\" style=\"margin:0 0 22px;background:{PANEL};border:1px solid {LINE};border-radius:12px;\"><tr><td style=\"padding:16px;\">{}</td></tr></table>",
            heading(&p.title, &p.hint),
            picture(&p.shape, s.tone, brand.short())
        );
    }

    body.push_str(&facts(&s.facts));

    if !s.todo.is_empty() {
        body.push_str(&heading("What to do now", ""));
        body.push_str(&todo(&s.todo, c.main));
    }

    if let Some(l) = &s.links {
        body.push_str(&actions(l));
    }

    let hero = Hero { tone: s.tone, pill: s.pill, icon: Some(s.icon), headline: &s.headline, sub: &s.sub };

    page(&hero, &s.meaning.words(), &body, &small_print(s), brand)
}

#[cfg(test)]
mod tests;
