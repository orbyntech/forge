//! The timelines and the last 24 hours of an alert email.

use forge_core::Timestamp;

use super::super::icons::Icon;
use super::super::plot::{Case, Plot};
use super::super::words::{Text, capital, date, name, ordinal_word, when};
use super::{Hour, Picture, Shape, Step, Tone};

const HOUR: i64 = 3_600_000;
/// Earlier reminders a timeline names; the rest is one line.
const MAX_REMINDERS_SHOWN: usize = 3;

fn step(c: &Case<'_>, at: Timestamp, what: impl Into<Text>, tone: Tone, icon: Icon) -> Step {
    Step { at: when(c.times, at, c.now), what: what.into(), tone, icon }
}

/// The line that says what happened.
fn began(c: &Case<'_>, plot: &Plot, tone: Tone) -> Step {
    step(c, c.alarm.fired_at, plot.happened.clone(), tone, plot.icon.unwrap_or(Icon::BellRingWhite))
}

/// The last 24 hours, for a problem that is there or not.
pub(super) fn day(c: &Case<'_>, plot: &Plot) -> Option<Picture> {
    let rule = c.bg.rule.as_ref().filter(|_| plot.on_off)?;
    let start = c.now.0 - 24 * HOUR;

    let hours = (0..24)
        .map(|h| {
            let (from, to) = (start + h * HOUR, start + (h + 1) * HOUR);
            let there = |f: Timestamp, t: Option<Timestamp>| f.0 < to && t.is_none_or(|t| t.0 > from);

            if there(c.alarm.fired_at, c.alarm.resolved_at) || c.bg.episodes.iter().any(|e| there(e.from, e.to)) {
                Hour::Problem
            } else if rule.created_at.0 >= to {
                Hour::Unknown
            } else {
                Hour::Fine
            }
        })
        .collect();

    Some(Picture::new(
        "The last 24 hours",
        "each block is one hour, red when this problem was there",
        Shape::Day { hours, from: date(c.times, Timestamp(start)) },
    ))
}

pub(super) fn solved(c: &Case<'_>, plot: &Plot, until: Timestamp, tone: Tone) -> Picture {
    let steps = vec![
        began(c, plot, tone),
        step(c, until, Text::default().bold(plot.normal.clone()), Tone::Green, Icon::CheckWhite),
    ];

    Picture::new("What happened", "", Shape::Steps(steps))
}

pub(super) fn ended(c: &Case<'_>, plot: &Plot, why: String, gone: bool, tone: Tone) -> Picture {
    let at = c.alarm.resolved_at.unwrap_or(c.now);
    let mut steps = vec![began(c, plot, tone), step(c, at, Text::default().bold(why), Tone::Grey, Icon::EyeOffWhite)];

    if !gone {
        steps.push(Step {
            at: "?".to_owned(),
            what: "No sign that it was solved".into(),
            tone: Tone::Amber,
            icon: Icon::XWhite,
        });
    }

    Picture::new("What happened", "", Shape::Steps(steps))
}

pub(super) fn reminders(c: &Case<'_>, plot: &Plot, tone: Tone) -> Picture {
    let mut steps = vec![began(c, plot, tone)];
    let earlier: Vec<_> = c.bg.sent.iter().filter(|s| s.reminder).collect();
    let hidden = earlier.len().saturating_sub(MAX_REMINDERS_SHOWN);

    if let Some(first) = c.bg.sent.iter().find(|s| !s.reminder) {
        steps.push(step(c, first.at, "First mail about it", Tone::Grey, Icon::SendWhite));
    }

    for (n, s) in earlier.iter().enumerate().skip(hidden) {
        let mut text = ordinal_word(n + 1);
        text.push_str(" reminder");
        steps.push(step(c, s.at, capital(&text), Tone::Grey, Icon::BellRingWhite));
    }

    let this =
        Text::default().bold(capital(&format!("{} reminder", ordinal_word(earlier.len() + 1)))).plain(" (this mail)");
    steps.push(step(c, c.now, this, Tone::Amber, Icon::BellRingWhite));

    Picture::new("What happened so far", "", Shape::Steps(steps))
}

/// The silence and the problem, in the order they came.
pub(super) fn silence(c: &Case<'_>, plot: &Plot, tone: Tone) -> Option<Picture> {
    let s = c.bg.silence.as_ref()?;
    let reason = name(&s.reason);
    let named = if reason.is_empty() {
        "A silence began".to_owned()
    } else {
        format!("Silence \u{201c}{reason}\u{201d} began")
    };

    let quiet = step(c, s.from, named, Tone::Grey, Icon::EyeOffWhite);
    let problem = began(c, plot, tone);
    let over = Text::default().bold("The silence ended").plain(", so you get this mail now");
    let mut steps = if c.alarm.fired_at < s.from { vec![problem, quiet] } else { vec![quiet, problem] };
    steps.push(step(c, s.to, over, Tone::Amber, Icon::BellRingWhite));

    Some(Picture::new("What happened", "", Shape::Steps(steps)))
}
