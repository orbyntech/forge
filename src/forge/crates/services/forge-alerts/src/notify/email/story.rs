//! What an alert email tells: headline, meaning, pictures, facts and steps.
//! The subject, the designed part and the plain-text part are all written
//! from one [`Story`], so they never disagree (D-354).

mod timeline;

use forge_core::Timestamp;
use forge_core::alerts::{AlarmState, Severity};
use forge_core::mail_brand::MailBrand;
use forge_core::notifications::DeliveryEvent;
use forge_core::shown_time::ShownTime;

use super::super::background::{Background, ServiceCopy};
use super::super::payload::{AlarmView, Payload};
use super::icons::Icon;
use super::plot::{Case, Plot, Todo, plot, todo};
use super::words::{Text, capital, name, number, ordinal, ordinal_word, span, when};
use crate::end_reason;

/// Who the message is for: names of the policy and channel that sent it,
/// as they were when the delivery was planned. And how it writes times and
/// whose name it carries.
#[derive(Debug, Clone, Copy)]
pub struct Why<'a> {
    pub policy: &'a str,
    pub channel: &'a str,
    pub times: &'a dyn ShownTime,
    pub brand: &'a MailBrand,
}

/// The label of the rule in the small print.
pub(super) const RULE: &str = "Alert rule";

/// The colour of a mail and of its parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Red,
    Orange,
    Amber,
    Blue,
    Green,
    Grey,
    Violet,
}

/// One email, before it is laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub tone: Tone,
    pub icon: Icon,
    pub pill: &'static str,
    /// The subject after its `[FIRING]`.
    pub subject: String,
    pub headline: String,
    pub sub: String,
    pub meaning: Text,
    pub note: Option<Text>,
    pub pictures: Vec<Picture>,
    pub facts: Vec<Fact>,
    pub todo: Vec<Todo>,
    pub links: Option<Links>,
    /// Small print: the rule, the value and the full times.
    pub small: Vec<(String, String)>,
    pub why: String,
}

/// Where the reader can go. Console addresses only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links {
    pub main: (&'static str, String),
    /// Take the alarm, or silence it: only while it fires. Both open the
    /// console, which asks before it changes anything: mail scanners follow
    /// links.
    pub take: Option<String>,
    pub silence: Option<String>,
    pub rules: String,
    pub policies: String,
}

/// A fact with an icon: `Belongs to`, `shop / production`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub icon: Icon,
    pub label: String,
    pub value: String,
    pub more: String,
}

impl Fact {
    pub fn new(icon: Icon, label: &str, value: impl Into<String>, more: impl Into<String>) -> Self {
        Self { icon, label: label.to_owned(), value: value.into(), more: more.into() }
    }
}

/// A picture with its title.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub title: String,
    pub hint: String,
    pub shape: Shape,
}

impl Picture {
    pub fn new(title: impl Into<String>, hint: impl Into<String>, shape: Shape) -> Self {
        Self { title: title.into(), hint: hint.into(), shape }
    }
}

/// What a picture shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Forge, the node it cannot reach, and the service behind that.
    Chain {
        node: String,
        behind: Option<String>,
    },
    Copies(Vec<ServiceCopy>),
    Meter(Meter),
    /// The last 24 hours, and when they began.
    Day {
        hours: Vec<Hour>,
        from: String,
    },
    Steps(Vec<Step>),
    /// The colours of the mails, in a test message.
    Colours,
}

/// A measurement in percent.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    pub percent: f64,
    pub shown: String,
    pub word: &'static str,
    pub limit: Option<f64>,
    pub note: Option<String>,
}

/// One hour of the last 24.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hour {
    Fine,
    Problem,
    /// The rule did not exist yet.
    Unknown,
}

/// One line of a timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub at: String,
    pub what: Text,
    pub tone: Tone,
    pub icon: Icon,
}

const fn severity_tone(s: Severity) -> Tone {
    match s {
        Severity::Critical => Tone::Red,
        Severity::Major => Tone::Orange,
        Severity::Warning => Tone::Amber,
        Severity::Info => Tone::Blue,
    }
}

const fn severity_word(s: Severity) -> &'static str {
    match s {
        Severity::Critical => "Critical",
        Severity::Major => "Major",
        Severity::Warning => "Warning",
        Severity::Info => "Info",
    }
}

/// The story of a delivery.
#[must_use]
pub fn story(p: &Payload, bg: &Background, why: Why<'_>) -> Story {
    let now = bg.now.unwrap_or(p.event.at);

    let Some(alarm) = &p.alarm else { return test(p, now, why) };

    let case = Case { p, alarm, bg, times: why.times, forge: why.brand.short(), now };
    let plot = plot(&case);

    match p.event.kind {
        DeliveryEvent::Resolved => resolved(&case, plot, why),
        DeliveryEvent::Ended => ended(&case, plot, why),
        DeliveryEvent::Reminder => reminder(&case, plot, why),
        DeliveryEvent::Fired | DeliveryEvent::Test => fired(&case, plot, why),
    }
}

/// The parts every story about an alarm shares.
fn base(c: &Case<'_>, plot: &Plot, why: Why<'_>) -> Story {
    let tone = severity_tone(c.alarm.severity);

    Story {
        tone,
        icon: plot.icon.unwrap_or(Icon::BellRingWhite),
        pill: severity_word(c.alarm.severity),
        subject: String::new(),
        headline: String::new(),
        sub: String::new(),
        meaning: Text::default(),
        note: None,
        pictures: Vec::new(),
        facts: Vec::new(),
        todo: Vec::new(),
        links: links(c.p, c.alarm),
        small: small(c, plot),
        why: reason(why),
    }
}

/// `Since 13:12 · 4 minutes`.
fn since(c: &Case<'_>) -> String {
    let open = c.now.0 - c.alarm.fired_at.0;
    let at = when(c.times, c.alarm.fired_at, c.now);

    if open < 60_000 { format!("Since {at} \u{b7} just now") } else { format!("Since {at} \u{b7} {}", span(open)) }
}

fn fired(c: &Case<'_>, plot: Plot, why: Why<'_>) -> Story {
    let mut s = base(c, &plot, why);

    s.sub = match &plot.sub {
        Some(x) => format!("{x} \u{b7} {}", since(c).replacen('S', "s", 1)),
        None => since(c),
    };

    s.meaning = plot.meaning.clone();

    if c.p.after_silence.is_some() {
        s.meaning = Text::from(
            "This was held back while the alarms were silent. The silence is over and the problem is still there. ",
        );
        s.meaning.0.extend(plot.meaning.0.iter().cloned());
        s.pictures.extend(timeline::silence(c, &plot, s.tone));
    }

    s.pictures.extend(plot.pictures.iter().cloned());
    s.pictures.extend(timeline::day(c, &plot));
    s.facts = plot.facts.clone();
    s.facts.extend(this_week(c));
    s.headline = plot.headline.unwrap_or_else(|| plot.fired.clone());
    s.subject = plot.fired;
    s.todo = plot.todo;

    s
}

fn reminder(c: &Case<'_>, plot: Plot, why: Why<'_>) -> Story {
    let mut s = base(c, &plot, why);
    let open = span(c.now.0 - c.alarm.fired_at.0);
    let earlier = c.bg.sent.iter().filter(|x| x.reminder).count();
    let mut text = format!("This is the {} reminder.", ordinal_word(earlier + 1));

    match c.bg.next_reminder {
        Some(next) if next > c.now => {
            text.push_str(&format!(" The next one comes at {}.", when(c.times, next, c.now)));
        }
        _ => {}
    }

    s.icon = Icon::BellRingWhite;
    s.pill = "Still open";
    s.subject = format!("{} for {open}", plot.lasting);
    s.headline = plot.still.clone();

    s.sub = match c.node().filter(|_| !c.is_node()) {
        Some(n) => format!("On {} \u{b7} for {open} now", name(&n.name)),
        None => format!("For {open} now"),
    };

    s.meaning = text.into();

    if !c.alarm.acknowledged {
        let note = Text::default().bold("Nobody is working on this yet.");
        s.note = Some(if s.links.is_some() {
            note.plain(" Press \u{201c}I\u{2019}m on it\u{201d} if you take it.")
        } else {
            note
        });
    }

    s.pictures.push(timeline::reminders(c, &plot, s.tone));
    s.facts = plot.facts;
    s.todo = plot.todo;

    s
}

fn resolved(c: &Case<'_>, plot: Plot, why: Why<'_>) -> Story {
    let mut s = base(c, &plot, why);
    let until = c.alarm.resolved_at.unwrap_or(c.now);
    let took = span(until.0 - c.alarm.fired_at.0);

    s.pictures.push(timeline::solved(c, &plot, until, s.tone));
    s.pictures.extend(timeline::day(c, &plot));
    s.tone = Tone::Green;
    s.icon = Icon::CheckWhite;
    s.pill = "Solved";
    s.subject = format!("{} after {took}", plot.back);
    s.sub = format!("The problem lasted {took}");
    s.meaning = Text::default().bold("You don\u{2019}t need to do anything.");
    s.headline = plot.normal;

    if c.p.after_silence.is_some() {
        s.note = Some("A silence held this mail back until now.".into());
    }

    // What still says something once it is over.
    s.facts = plot.facts.into_iter().filter(|f| f.icon == Icon::FolderTreeBlue).collect();
    s.facts.extend(this_week(c));

    s
}

fn ended(c: &Case<'_>, plot: Plot, why: Why<'_>) -> Story {
    let mut s = base(c, &plot, why);
    let title = name(&c.alarm.title);
    let reason = c.alarm.end_reason.as_deref();
    let gone = reason == Some(end_reason::RESOURCE_DELETED);

    let (step, then) = match reason {
        Some(end_reason::RULE_DELETED) => {
            (format!("The rule \u{201c}{title}\u{201d} was deleted"), "somebody deleted the alert rule")
        }
        Some(end_reason::RULE_DISABLED) => {
            (format!("The rule \u{201c}{title}\u{201d} was turned off"), "somebody turned off the alert rule")
        }
        Some(end_reason::RULE_CHANGED) => {
            (format!("The rule \u{201c}{title}\u{201d} was changed"), "somebody changed the alert rule")
        }
        Some(end_reason::RESOURCE_DELETED) => (format!("It was deleted from {}", c.forge), "it was deleted"),
        Some(other) => (format!("No longer watched: {}", name(other)), "the alert rule stopped watching it"),
        None => ("No longer watched".to_owned(), "the alert rule stopped watching it"),
    };

    s.pictures.push(timeline::ended(c, &plot, step, gone, s.tone));
    s.tone = Tone::Grey;
    s.icon = Icon::EyeOffWhite;
    s.pill = "Not watched";
    s.headline = format!("{} no longer watches {}", c.forge, plot.watched);
    s.facts = plot.facts.into_iter().filter(|f| f.icon == Icon::FolderTreeBlue).collect();

    if gone {
        s.subject = format!("{} (it was deleted)", s.headline);
        s.sub = "It was deleted".to_owned();
        s.meaning = "There was an open alarm. It is closed, because there is nothing left to watch.".into();

        return s;
    }

    s.subject = format!("{} (the problem may remain)", s.headline);
    s.sub = "The problem may still be there".to_owned();
    s.meaning =
        format!("The alarm was open. Then {then}, so {} can\u{2019}t tell you when the problem is solved.", c.forge)
            .into();
    s.todo = vec![
        todo("Check that the problem is gone", "Nobody gets a mail about it any more."),
        if reason == Some(end_reason::RULE_CHANGED) {
            todo(
                "Wait for the changed rule",
                "If the problem is still there, the rule in its new form tells you again.",
            )
        } else {
            todo("Do you still want to be warned?", "Then turn the rule on again, or make a new one.")
        },
    ];

    s
}

fn test(p: &Payload, now: Timestamp, why: Why<'_>) -> Story {
    let channel = name(why.channel);
    let from =
        if channel.is_empty() { "a channel".to_owned() } else { format!("the channel \u{201c}{channel}\u{201d}") };

    Story {
        tone: Tone::Violet,
        icon: Icon::SendWhite,
        pill: "Test",
        subject: format!("Test mail from {}", name(&why.brand.name)),
        headline: "It works!".to_owned(),
        sub: "This channel can send mail".to_owned(),
        meaning: Text::from("Somebody pressed ")
            .bold("Send test")
            .plain(format!(" on {from}. "))
            .bold("There is no problem."),
        note: None,
        pictures: vec![Picture::new("What the colours mean", "", Shape::Colours)],
        facts: Vec::new(),
        todo: Vec::new(),
        links: None,
        small: vec![("Sent".to_owned(), why.times.show(now.max(p.event.at)))],
        why: format!("Sent through {from}."),
    }
}

/// `This week: 2nd time`, when it was there before.
fn this_week(c: &Case<'_>) -> Option<Fact> {
    let before = c.bg.episodes.iter().filter(|e| e.from < c.alarm.fired_at);
    let last = before.clone().map(|e| e.from).max()?;
    let nth = before.count() + 1;

    Some(Fact::new(
        Icon::RotateCcwBlue,
        "In the last 7 days",
        format!("{} time", ordinal(nth)),
        format!("before: {}", super::words::date(c.times, last)),
    ))
}

fn small(c: &Case<'_>, plot: &Plot) -> Vec<(String, String)> {
    let mut out =
        vec![(RULE.to_owned(), name(&c.alarm.title)), ("Severity".to_owned(), c.alarm.severity.as_str().to_owned())];
    let percent = c.subject().ends_with("percent");

    let value = c
        .word()
        .map(name)
        .or_else(|| c.number().map(|v| format!("{}{}", number(v, None), if percent { "%" } else { "" })));

    if let Some(v) = value {
        // The alarm keeps the value that opened it, not the one that closed it.
        let label =
            if c.alarm.state == AlarmState::Firing { capital(plot.label) } else { format!("First {}", plot.label) };
        out.push((label, v));
    }

    out.push(("Began".to_owned(), c.times.show(c.alarm.fired_at)));

    if let Some(at) = c.alarm.resolved_at {
        let label = if c.alarm.state == AlarmState::Ended { "Closed" } else { "Solved" };
        out.push((label.to_owned(), c.times.show(at)));
    }

    out
}

fn reason(why: Why<'_>) -> String {
    let quoted = |x: &str| format!("\u{201c}{}\u{201d}", name(x));

    match (why.policy.trim(), why.channel.trim()) {
        ("", "") => "You get this mail from a notification channel.".to_owned(),
        ("", c) => format!("You get this mail through the channel {}.", quoted(c)),
        (p, "") => format!("You get this mail through the policy {}.", quoted(p)),
        (p, c) => format!("You get this mail through the policy {} and the channel {}.", quoted(p), quoted(c)),
    }
}

/// The links, when the console has an address (an absolute `http(s)` URL).
fn links(p: &Payload, a: &AlarmView) -> Option<Links> {
    let alarm = p.links.as_ref()?.alarm.as_str();

    if !(alarm.starts_with("https://") || alarm.starts_with("http://")) {
        return None;
    }

    let (base, _) = alarm.split_once("/alerts?")?;
    let firing = a.state == AlarmState::Firing;
    let label = if firing || p.event.kind == DeliveryEvent::Ended { "Open the alarm" } else { "See what happened" };

    Some(Links {
        main: (label, alarm.to_owned()),
        take: (firing && !a.acknowledged).then(|| format!("{alarm}&do=take")),
        silence: firing.then(|| format!("{alarm}&do=silence")),
        rules: format!("{base}/alerts?tab=rules"),
        policies: format!("{base}/alerts?tab=policies"),
    })
}
