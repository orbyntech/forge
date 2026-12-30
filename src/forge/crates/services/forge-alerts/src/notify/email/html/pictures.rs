//! The pictures of an alert email, made of table cells: what Forge reaches,
//! the copies of a service, a meter, the last 24 hours and a timeline.

use std::fmt::Write as _;

use super::super::icons::Icon;
use super::super::plain::copy_state;
use super::super::story::{Hour, Meter, Shape, Step, Tone};
use super::super::words::number;
use super::{ACCENT, FG, LINE, MUTED, PANEL, T, e, icon, rich, shades};
use crate::notify::background::ServiceCopy;

/// Between two things that have no connection to show.
const GAP: &str = "#cfdbe5";

/// `tone` is the mail's own.
pub(super) fn picture(s: &Shape, tone: Tone, forge: &str) -> String {
    match s {
        Shape::Chain { node, behind } => chain(node, behind.as_deref(), forge),
        Shape::Copies(copies) => copies_of(copies),
        Shape::Meter(m) => meter(m, tone),
        Shape::Day { hours, from } => day(hours, from),
        Shape::Steps(s) => steps(s),
        Shape::Colours => colours(),
    }
}

struct Tile<'a> {
    icon: Icon,
    name: &'a str,
    state: &'a str,
    colour: &'a str,
    tint: &'a str,
}

fn tile(t: &Tile<'_>) -> String {
    // The lines take all the room they get, so a short name is kept whole.
    let short = t.name.chars().count() <= 12;
    let wrap = if short { "white-space:nowrap;" } else { "word-break:break-word;" };

    format!(
        "<td align=\"center\" width=\"84\" style=\"width:84px;vertical-align:top;\"><table {T}><tr>\
         <td align=\"center\" width=\"48\" height=\"48\" style=\"width:48px;height:48px;background:{};border:2px solid {};border-radius:14px;\">{}</td></tr></table>\
         <div style=\"margin-top:7px;font-size:13px;line-height:17px;font-weight:700;color:{FG};{wrap}\">{}</div>\
         <div style=\"font-size:12px;line-height:16px;color:{};font-weight:600;white-space:nowrap;\">{}</div></td>",
        t.tint,
        t.colour,
        icon(t.icon, 24),
        e(t.name),
        t.colour,
        e(t.state)
    )
}

/// The line between two tiles, as high as a tile so that it meets its
/// middle; broken with a cross, or not known.
fn wire(colour: &str, broken: bool, width: u8) -> String {
    let half = format!(
        "<td style=\"vertical-align:middle;font-size:0;line-height:0;\"><div style=\"border-top:2px dashed {colour};font-size:0;line-height:0;height:0;\"></div></td>"
    );

    let inside = if broken {
        format!(
            "{half}<td width=\"20\" align=\"center\" style=\"vertical-align:middle;\"><span style=\"display:block;width:20px;height:20px;border-radius:10px;background:{colour};font-size:0;line-height:20px;\">{}</span></td>{half}",
            icon(Icon::XWhite, 12)
        )
    } else {
        half
    };

    format!(
        "<td width=\"{width}%\" style=\"vertical-align:top;\"><table {T} width=\"100%\"><tr style=\"height:52px;\">{inside}</tr></table></td>"
    )
}

fn chain(node: &str, behind: Option<&str>, forge: &str) -> String {
    let red = shades(Tone::Red);
    let width = if behind.is_some() { 50 } else { 100 };
    let mut cells = tile(&Tile {
        icon: Icon::HexagonBlue,
        name: forge,
        state: "works",
        colour: ACCENT,
        tint: shades(Tone::Blue).tint,
    });
    cells.push_str(&wire(red.main, true, width));
    cells.push_str(&tile(&Tile {
        icon: Icon::ServerRed,
        name: node,
        state: "no answer",
        colour: red.main,
        tint: red.tint,
    }));

    if let Some(b) = behind {
        cells.push_str(&wire(GAP, false, width));
        cells.push_str(&tile(&Tile {
            icon: Icon::BoxGrey,
            name: b,
            state: "unknown",
            colour: MUTED,
            tint: shades(Tone::Grey).tint,
        }));
    }

    format!("<table {T} width=\"100%\"><tr>{cells}</tr></table>")
}

/// Two copies in a row.
fn copies_of(copies: &[ServiceCopy]) -> String {
    let mut out = format!("<table {T} width=\"100%\">");

    for (row, pair) in copies.chunks(2).enumerate() {
        let top = if row == 0 { 0 } else { 10 };
        out.push_str("<tr>");

        for (n, c) in pair.iter().enumerate() {
            let (picture, tone) = match c.up {
                Some(true) => (Icon::ServerGreen, Tone::Green),
                Some(false) => (Icon::ServerRed, Tone::Red),
                None => (Icon::ServerGrey, Tone::Grey),
            };

            let s = shades(tone);
            let side = if n == 0 { "0 5px 0 0" } else { "0 0 0 5px" };
            let _ = write!(
                out,
                "<td width=\"50%\" style=\"vertical-align:top;padding:{side};\"><table {T} width=\"100%\" style=\"margin-top:{top}px;background:{};border-radius:10px;\"><tr>\
                 <td width=\"4\" style=\"background:{};border-radius:10px 0 0 10px;font-size:0;\">&nbsp;</td>\
                 <td width=\"34\" align=\"center\" style=\"padding:12px 0 12px 10px;\">{}</td>\
                 <td style=\"padding:10px;\"><div style=\"font-size:14px;line-height:19px;font-weight:700;color:{FG};word-break:break-word;\">{}</div>\
                 <div style=\"font-size:13px;line-height:18px;font-weight:600;color:{};\">{}</div></td></tr></table></td>",
                s.tint,
                s.main,
                icon(picture, 22),
                e(&c.node),
                s.main,
                copy_state(c.up)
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

fn meter(m: &Meter, tone: Tone) -> String {
    let colour = shades(tone).main;
    let used = m.percent.clamp(0.0, 100.0);

    // Up to the limit, over it, and what is left. Widths in whole percent.
    let calm = m.limit.map_or(0.0, |l| l.clamp(0.0, used)).round();
    let parts = [(calm, "#e0b060"), (used.round() - calm, colour), (100.0 - used.round(), "#e3ebf1")];
    let shown: Vec<_> = parts.iter().filter(|(w, _)| *w >= 1.0).collect();
    let mut bar = String::new();

    for (n, (w, c)) in shown.iter().enumerate() {
        let radius = match (n == 0, n + 1 == shown.len()) {
            (true, true) => "8px",
            (true, false) => "8px 0 0 8px",
            (false, true) => "0 8px 8px 0",
            (false, false) => "0",
        };

        let _ = write!(
            bar,
            "<td width=\"{w:.0}%\" style=\"height:16px;background:{c};border-radius:{radius};font-size:0;line-height:0;\">&nbsp;</td>"
        );
    }

    let mut out = format!(
        "<table {T} width=\"100%\"><tr><td style=\"font-size:34px;line-height:38px;font-weight:800;color:{colour};\">{}%<span style=\"font-size:14px;font-weight:600;color:{MUTED};\"> {}</span></td>\
         <td align=\"right\" style=\"vertical-align:bottom;font-size:13px;line-height:18px;color:{MUTED};\">{}</td></tr></table>\
         <table {T} width=\"100%\" style=\"margin:10px 0 4px;\"><tr>{bar}</tr></table>",
        e(&m.shown),
        e(m.word),
        e(m.note.as_deref().unwrap_or(""))
    );

    if let Some(l) = m.limit {
        let words = format!(
            "<td width=\"{:.0}%\" align=\"right\" style=\"font-size:12px;line-height:16px;color:{MUTED};\">warning from {}% &#9650;</td><td></td>",
            l.clamp(30.0, 100.0),
            number(l, None)
        );

        // Under a limit far to the left there is no room for the words.
        let words = if l < 30.0 { words.replace(" &#9650;", "") } else { words };
        let _ = write!(out, "<table {T} width=\"100%\"><tr>{words}</tr></table>");
    }

    out
}

fn day(hours: &[Hour], from: &str) -> String {
    let cells: String = hours
        .iter()
        .map(|h| {
            let colour = match h {
                Hour::Fine => "#53b894",
                Hour::Problem => "#d9566a",
                Hour::Unknown => GAP,
            };

            format!("<td style=\"height:26px;background:{colour};border-right:2px solid {PANEL};border-radius:3px;font-size:0;line-height:0;\">&nbsp;</td>")
        })
        .collect();

    format!(
        "<table {T} width=\"100%\" style=\"table-layout:fixed;\"><tr>{cells}</tr></table>\
         <table {T} width=\"100%\" style=\"margin-top:5px;\"><tr><td style=\"font-size:12px;color:{MUTED};\">{}</td>\
         <td align=\"right\" style=\"font-size:12px;color:{MUTED};\">now</td></tr></table>",
        e(from)
    )
}

fn steps(steps: &[Step]) -> String {
    let mut out = format!("<table {T} width=\"100%\">");

    for (n, s) in steps.iter().enumerate() {
        let last = n + 1 == steps.len();
        let tail = if last {
            String::new()
        } else {
            format!("<div style=\"width:2px;height:16px;margin:0 auto;background:{LINE};font-size:0;\">&nbsp;</div>")
        };

        let _ = write!(
            out,
            "<tr><td width=\"58\" style=\"vertical-align:top;padding-right:10px;font-size:13px;line-height:24px;color:{MUTED};white-space:nowrap;\">{}</td>\
             <td width=\"24\" align=\"center\" style=\"vertical-align:top;\"><span style=\"display:inline-block;width:24px;height:24px;border-radius:12px;background:{};line-height:22px;\">{}</span>{tail}</td>\
             <td style=\"vertical-align:top;padding:0 0 {}px 12px;font-size:14px;line-height:22px;color:{FG};\">{}</td></tr>",
            e(&s.at),
            shades(s.tone).main,
            icon(s.icon, 14),
            if last { 0 } else { 12 },
            rich(&s.what)
        );
    }

    out.push_str("</table>");

    out
}

/// What the colours of the mails mean.
fn colours() -> String {
    let cells: String = [
        (Tone::Red, Icon::PowerOffWhite, "Red", "act now"),
        (Tone::Amber, Icon::HardDriveWhite, "Orange", "look soon"),
        (Tone::Green, Icon::CheckWhite, "Green", "solved"),
        (Tone::Grey, Icon::EyeOffWhite, "Grey", "not watched"),
    ]
    .into_iter()
    .map(|(tone, i, name, means)| {
        format!(
            "<td align=\"center\" width=\"25%\"><span style=\"display:inline-block;width:40px;height:40px;border-radius:20px;background:{};line-height:38px;\">{}</span>\
             <div style=\"margin-top:6px;font-size:13px;font-weight:700;color:{FG};\">{name}</div>\
             <div style=\"font-size:12px;color:{MUTED};\">{means}</div></td>",
            shades(tone).main,
            icon(i, 20)
        )
    })
    .collect();

    format!("<table {T} width=\"100%\"><tr>{cells}</tr></table>")
}
