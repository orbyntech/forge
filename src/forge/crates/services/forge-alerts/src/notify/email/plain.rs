//! The plain-text part of an alert email: the same story, without pictures.

use std::fmt::Write as _;

use super::story::{Hour, Shape, Story};
use super::words::{Text, count, line, number};

/// Up, down or not known, in words.
pub(super) const fn copy_state(up: Option<bool>) -> &'static str {
    match up {
        Some(true) => "runs",
        Some(false) => "stopped",
        None => "unknown",
    }
}

fn text(t: &Text) -> String {
    line(&t.words())
}

/// The body. `alarm` is the alarm's and the delivery's id, for whoever looks
/// for them in a log.
pub(super) fn plain(s: &Story, forge: &str, ids: &str) -> String {
    let mut out = format!("{}\n{}\n\n{}\n", line(&s.headline), line(&s.sub), text(&s.meaning));

    if let Some(n) = &s.note {
        let _ = write!(out, "\n{}\n", text(n));
    }

    for p in &s.pictures {
        if let Some(lines) = shape(&p.shape, forge) {
            let _ = write!(out, "\n{}:\n", line(&p.title));

            for l in lines {
                let _ = writeln!(out, "  {}", line(&l));
            }
        }
    }

    if !s.facts.is_empty() {
        out.push('\n');
    }

    for f in &s.facts {
        let more = if f.more.is_empty() { String::new() } else { format!(" ({})", f.more) };
        let _ = writeln!(out, "{}", line(&format!("{}: {}{more}", f.label, f.value)));
    }

    if !s.todo.is_empty() {
        out.push_str("\nWhat to do now:\n");
    }

    for (n, t) in s.todo.iter().enumerate() {
        let _ = writeln!(out, "  {}. {}: {}", n + 1, text(&t.what).trim_end_matches(['.', ':']), text(&t.how));
    }

    if let Some(l) = &s.links {
        let _ = write!(out, "\n{}: {}\n", l.main.0, l.main.1);

        if let Some(take) = &l.take {
            let _ = writeln!(out, "I'm on it: {take}");
        }

        if let Some(silence) = &l.silence {
            let _ = writeln!(out, "Silence this alarm: {silence}");
        }
    }

    out.push('\n');

    for (label, value) in &s.small {
        let _ = writeln!(out, "{label}: {}", line(value));
    }

    let _ = write!(out, "{}\n{ids}\n", line(&s.why));

    out
}

/// A picture in lines, or `None` when the words around it say it already.
fn shape(s: &Shape, forge: &str) -> Option<Vec<String>> {
    match s {
        Shape::Chain { node, behind } => {
            let mut lines = vec![format!("{forge}: works"), format!("{node}: no answer")];
            lines.extend(behind.as_ref().map(|b| format!("{b}: unknown")));

            Some(lines)
        }
        Shape::Copies(copies) => Some(copies.iter().map(|c| format!("{}: {}", c.node, copy_state(c.up))).collect()),
        Shape::Meter(m) => {
            let limit = m.limit.map_or_else(String::new, |l| format!(", the rule warns from {}%", number(l, None)));
            let note = m.note.as_ref().map_or_else(String::new, |n| format!(" ({n})"));

            Some(vec![format!("{}% {}{note}{limit}", m.shown, m.word)])
        }
        Shape::Day { hours, .. } => {
            let bad = hours.iter().filter(|h| **h == Hour::Problem).count();

            Some(vec![format!("this problem was there in {}", count(bad, "hour", "hours"))])
        }
        Shape::Steps(steps) => Some(steps.iter().map(|x| format!("{}  {}", x.at, x.what.words())).collect()),
        Shape::Colours => None,
    }
}
