//! The parts of an alert email under its pictures: the note, the facts, the
//! steps, the buttons and the small print.

use std::fmt::Write as _;

use super::super::plot::Todo;
use super::super::story::{Fact, Links, RULE, Story, Tone};
use super::super::words::Text;
use super::{ACCENT, FG, MUTED, T, e, escape, icon, link, rich, shades};

/// A remark that stands out.
pub(super) fn note(t: &Text) -> String {
    format!(
        "<table {T} width=\"100%\" style=\"margin:0 0 20px;\"><tr>\
         <td width=\"4\" style=\"background:#e0a030;border-radius:4px 0 0 4px;font-size:0;\">&nbsp;</td>\
         <td style=\"padding:11px 14px;background:{};border-radius:0 10px 10px 0;font-size:14px;line-height:21px;color:{FG};\">{}</td></tr></table>",
        shades(Tone::Amber).tint,
        rich(t)
    )
}

/// Two facts in a row.
pub(super) fn facts(facts: &[Fact]) -> String {
    if facts.is_empty() {
        return String::new();
    }

    let mut out = format!("<table {T} width=\"100%\" style=\"margin:0 0 22px;\">");

    for pair in facts.chunks(2) {
        out.push_str("<tr>");

        for f in pair {
            let more = if f.more.is_empty() {
                String::new()
            } else {
                format!("<div style=\"font-size:12px;line-height:16px;color:{MUTED};\">{}</div>", e(&f.more))
            };

            let _ = write!(
                out,
                "<td width=\"50%\" style=\"padding:7px 8px 7px 0;vertical-align:top;\"><table {T}><tr>\
                 <td width=\"38\" style=\"vertical-align:top;padding-right:10px;\"><span style=\"display:inline-block;width:38px;height:38px;border-radius:11px;background:#e8f1fb;text-align:center;line-height:36px;\">{}</span></td>\
                 <td><div style=\"font-size:12px;line-height:16px;color:{MUTED};\">{}</div>\
                 <div style=\"font-size:14px;line-height:19px;font-weight:700;color:{FG};word-break:break-word;\">{}</div>{more}</td></tr></table></td>",
                icon(f.icon, 19),
                e(&f.label),
                e(&f.value),
            );
        }

        if pair.len() == 1 {
            out.push_str("<td width=\"50%\"></td>");
        }

        out.push_str("</tr>");
    }

    out.push_str("</table>");

    out
}

/// The numbered steps.
pub(super) fn todo(steps: &[Todo], colour: &str) -> String {
    let mut out = format!("<table {T} width=\"100%\" style=\"margin:0 0 18px;\">");

    for (n, t) in steps.iter().enumerate() {
        let _ = write!(
            out,
            "<tr><td width=\"28\" style=\"padding:0 12px 12px 0;vertical-align:top;\"><span style=\"display:inline-block;width:28px;height:28px;border-radius:14px;background:{colour};color:#ffffff;font-size:14px;line-height:28px;font-weight:700;text-align:center;\">{}</span></td>\
             <td style=\"padding:3px 0 12px;vertical-align:top;\"><div style=\"font-size:14px;line-height:21px;font-weight:700;color:{FG};\">{}</div>\
             <div style=\"font-size:13px;line-height:19px;color:{MUTED};\">{}</div></td></tr>",
            n + 1,
            rich(&t.what),
            rich(&t.how)
        );
    }

    out.push_str("</table>");

    out
}

/// A button: the first one is filled.
pub(super) fn button(href: &str, label: &str, filled: bool) -> String {
    let (background, border, colour) = if filled { (ACCENT, ACCENT, "#ffffff") } else { ("#ffffff", "#c3d3e0", FG) };

    format!(
        "<td style=\"background:{background};border:1.5px solid {border};border-radius:9px;\"><a href=\"{}\" style=\"display:inline-block;padding:11px 20px;font-size:15px;line-height:20px;font-weight:700;color:{colour};text-decoration:none;\">{}</a></td>",
        escape(href),
        e(label)
    )
}

pub(super) fn actions(l: &Links) -> String {
    let mut row = button(&l.main.1, l.main.0, true);

    if let Some(take) = &l.take {
        let _ = write!(row, "<td width=\"10\"></td>{}", button(take, "I\u{2019}m on it", false));
    }

    let mut under = String::new();

    if l.take.is_some() {
        under.push_str("\u{201c}I\u{2019}m on it\u{201d} tells your team that somebody is working on this. ");
    }

    if let Some(silence) = &l.silence {
        under.push_str(&link(silence, "Silence this alarm"));
    }

    if !under.is_empty() {
        under = format!("<div style=\"margin:8px 0 0;font-size:12.5px;line-height:18px;color:{MUTED};\">{under}</div>");
    }

    format!("<table {T} style=\"margin:0 0 6px;\"><tr>{row}</tr></table>{under}")
}

/// The rule, the value and the full times, and why the reader got this.
pub(super) fn small_print(s: &Story) -> String {
    let mut lines = Vec::new();

    let facts: Vec<String> = s
        .small
        .iter()
        .map(|(label, value)| match (&s.links, label.as_str()) {
            (Some(l), RULE) => format!("{label} {}", link(&l.rules, value)),
            _ => format!("{label}: {}", e(value)),
        })
        .collect();
    lines.push(facts.join(" &middot; "));

    let change = s.links.as_ref().map(|l| format!(" {}", link(&l.policies, "Change who gets these mails")));
    lines.push(e(&s.why));

    if let (Some(c), Some(last)) = (change, lines.last_mut()) {
        last.push_str(&c);
    }

    lines.iter().map(|l| format!("<div style=\"margin:0 0 5px;\">{l}</div>")).collect()
}
