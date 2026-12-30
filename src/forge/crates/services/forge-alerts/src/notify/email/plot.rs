//! What an alarm means in plain words, by the family of its subject: what
//! happened, what that means for the reader and what to do.

mod node;
mod other;
mod service;
mod terminal;

use forge_core::Timestamp;
use forge_core::shown_time::ShownTime;

use super::super::background::{Background, NodeFacts, ServiceFacts};
use super::super::payload::{AlarmView, Payload};
use super::icons::Icon;
use super::story::{Fact, Picture};
use super::words::{Text, name};

/// The words for one alarm. Whole sentences come without a full stop when a
/// headline or a subject shows them.
#[derive(Debug, Clone, Default)]
pub(super) struct Plot {
    pub icon: Option<Icon>,
    /// `shop-web has stopped on lab-a`: the subject of a new alarm.
    pub fired: String,
    /// The same as a headline, when the subject says more (`91%`).
    pub headline: Option<String>,
    /// `shop-web is still stopped`.
    pub still: String,
    /// `shop-web has been stopped`; ` for 1 hour` follows.
    pub lasting: String,
    /// `shop-web is back to normal`.
    pub normal: String,
    /// `shop-web is back`; ` after 2 minutes` follows.
    pub back: String,
    /// `shop-web`: what is no longer watched.
    pub watched: String,
    /// One line of the timeline.
    pub happened: Text,
    /// More for the line under the headline, before the time.
    pub sub: Option<String>,
    /// What it means.
    pub meaning: Text,
    pub todo: Vec<Todo>,
    pub pictures: Vec<Picture>,
    pub facts: Vec<Fact>,
    /// The problem is there or not, so the last 24 hours say something.
    pub on_off: bool,
    /// What the value is, for the small print: `state`, `disk use`.
    pub label: &'static str,
}

/// One step of "What to do now".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    pub what: Text,
    pub how: Text,
}

pub(super) fn todo(what: impl Into<Text>, how: impl Into<Text>) -> Todo {
    Todo { what: what.into(), how: how.into() }
}

/// What a plot is written from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Case<'a> {
    pub p: &'a Payload,
    pub alarm: &'a AlarmView,
    pub bg: &'a Background,
    pub times: &'a dyn ShownTime,
    /// This installation's name in a sentence.
    pub forge: &'a str,
    pub now: Timestamp,
}

impl Case<'_> {
    pub fn subject(&self) -> &str {
        self.p.observation.as_ref().map_or("", |o| o.subject.as_str())
    }

    /// The observed value as a word.
    pub fn word(&self) -> Option<&str> {
        self.p.observation.as_ref()?.value.get("value")?.as_str()
    }

    /// The observed value as a number.
    pub fn number(&self) -> Option<f64> {
        self.p.observation.as_ref()?.value.get("value")?.as_f64()
    }

    /// The resource's name, or its id.
    pub fn who(&self) -> String {
        self.p.resource.as_ref().map_or_else(|| "it".to_owned(), |r| name(r.name.as_deref().unwrap_or(&r.id)))
    }

    pub fn node(&self) -> Option<&NodeFacts> {
        self.bg.node.as_ref()
    }

    pub fn service(&self) -> Option<&ServiceFacts> {
        self.bg.service.as_ref()
    }

    /// ` on lab-a`, or nothing when the node is not known.
    pub fn on_node(&self) -> String {
        self.node().map_or_else(String::new, |n| format!(" on {}", name(&n.name)))
    }

    /// The node's name, or `its node`.
    pub fn node_name(&self) -> String {
        self.node().map_or_else(|| "its node".to_owned(), |n| name(&n.name))
    }

    pub fn is_node(&self) -> bool {
        self.p.resource.as_ref().is_some_and(|r| r.kind == "server")
    }
}

/// The words for the alarm of `c`.
pub(super) fn plot(c: &Case<'_>) -> Plot {
    let subject = c.subject();

    let known = match subject.split('.').next().unwrap_or("") {
        "node" => node::plot(c),
        "app" | "health" => service::plot(c),
        "package" | "tls" => other::plot(c),
        "terminal" => terminal::plot(c),
        _ => None,
    };

    known.unwrap_or_else(|| other::any(c))
}
