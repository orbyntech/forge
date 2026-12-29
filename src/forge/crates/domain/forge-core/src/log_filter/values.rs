//! Counting the values of one name: "which customers have these errors".

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::compare::property;
use super::expr::{Operand, PlaceKind};
use super::fields::{self, Builtin};
use crate::log_level::SENT_LEVEL;
use crate::logs::LogEvent;

/// Most values one count returns.
pub const MAX_VALUES: u32 = 1_000;
/// Engines return at most one character more, so a longer value can be told.
pub const MAX_COUNTED_CHARS: usize = 500;
/// Longest name.
const MAX_NAME_CHARS: usize = 200;

/// Where the value of an event is read; ids are read as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueSource {
    Text(Operand),
    /// The nearest of the six levels.
    Level,
    ServiceId,
    NodeId,
}

/// What a name counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueField {
    /// The first one an event has is its value.
    pub sources: Vec<ValueSource>,
    /// The ids among the values stand for names of this kind.
    pub place: Option<PlaceKind>,
}

/// How often each value occurs, as an engine counts it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueCounts {
    /// Events that have a value.
    pub events: u64,
    /// Events without one.
    pub missing: u64,
    /// Different values.
    pub distinct: u64,
    /// Most frequent first, then by text.
    pub values: Vec<CountedValue>,
}

/// One value, cut after [`MAX_COUNTED_CHARS`] and one more character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountedValue {
    pub value: String,
    pub count: u64,
}

/// A name whose values cannot be counted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotCountable {
    #[error("`name` is a property or a built-in name such as @Level, up to {MAX_NAME_CHARS} characters")]
    Name,
    #[error("`{0}` is not a built-in name; they are {names}", names = fields::NAMES)]
    Unknown(String),
    #[error("the values of `{0}` cannot be counted; the chart shows events over time")]
    Time(String),
    #[error("the values of `{0}` cannot be counted; use @MessageTemplate")]
    EventType(String),
}

impl ValueField {
    /// Reads `name` the way a condition does: `@Level` is the built-in one,
    /// `Level` the event's own property when it has one.
    pub fn parse(name: &str) -> Result<Self, NotCountable> {
        let name = name.trim();

        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(NotCountable::Name);
        }

        let only_builtin = name.starts_with('@');
        let mut sources = Vec::new();
        let mut place = None;

        if !only_builtin {
            sources.push(ValueSource::Text(Operand::Property(property(name, true))));
        }

        match fields::builtin(name.strip_prefix('@').unwrap_or(name)) {
            Some(Builtin::Level) => {
                sources.push(ValueSource::Text(Operand::Property(property(SENT_LEVEL, false))));
                sources.push(ValueSource::Level);
            }
            Some(Builtin::Text(c)) => sources.push(ValueSource::Text(Operand::Column(c))),
            Some(Builtin::Place(kind)) => {
                sources.push(if kind == PlaceKind::Node { ValueSource::NodeId } else { ValueSource::ServiceId });
                place = Some(kind);
            }
            Some(Builtin::Time(_)) if only_builtin => return Err(NotCountable::Time(name.to_owned())),
            Some(Builtin::EventType) if only_builtin => return Err(NotCountable::EventType(name.to_owned())),
            None if only_builtin => return Err(NotCountable::Unknown(name.to_owned())),
            _ => {}
        }

        Ok(Self { sources, place })
    }
}

/// The value of `e`: what the first of `sources` it has reads.
#[must_use]
pub fn value_of<'e>(e: &'e LogEvent, sources: &[ValueSource]) -> Option<Cow<'e, str>> {
    sources.iter().find_map(|s| match s {
        ValueSource::Text(operand) => super::eval::read(e, operand),
        ValueSource::Level => Some(Cow::Borrowed(e.level.as_str())),
        ValueSource::ServiceId => e.service_id.map(|id| Cow::Owned(id.to_string())),
        ValueSource::NodeId => e.server_id.map(|id| Cow::Owned(id.to_string())),
    })
}
