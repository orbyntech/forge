//! The parsed form of a search.

use serde::{Deserialize, Serialize};

use crate::logs::LogLevel;
use crate::{ServerId, ServiceId};

/// A condition on a log event. Every condition is true or false, never
/// unknown: a comparison with a property the event does not have is false,
/// and `Not` of it is true.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogExpr {
    /// Every part holds.
    All(Vec<LogExpr>),
    /// At least one part holds.
    Any(Vec<LogExpr>),
    Not(Box<LogExpr>),
    /// The message or the exception contains this lowercase text, in any case.
    Text(String),
    /// A test on a value read as text.
    Value(Operand, Test),
    /// A test on one of the event's times, epoch ms.
    Time(TimeColumn, Cmp, i64),
    Levels(Vec<LogLevel>),
    EventType(u32),
    Services(Vec<ServiceId>),
    Nodes(Vec<ServerId>),
    /// A test on a name only the control plane knows. The server replaces it
    /// with [`LogExpr::Services`] or [`LogExpr::Nodes`] through
    /// [`LogExpr::resolve_places`]; left as it is, it matches nothing.
    Place(PlaceKind, Test),
}

/// What a [`Test`] reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operand {
    Property(PropertyName),
    Column(TextColumn),
}

/// A property of an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyName {
    /// The name as sent, dots included.
    pub name: String,
    /// The steps of a dotted name, tried when no property has the whole name.
    /// Empty for a name without dots, or one in double quotes.
    pub path: Vec<String>,
}

/// The text columns of an event. An empty column counts as missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextColumn {
    Message,
    Template,
    Exception,
    TraceId,
    SpanId,
    Source,
    Stream,
    Container,
    ContainerId,
    Stack,
    /// All properties as JSON text.
    Properties,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeColumn {
    /// When the event happened.
    Event,
    /// When Forge stored it.
    Ingested,
}

/// Names that belong to the control plane, not to the stored event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Service,
    Environment,
    Project,
    Node,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cmp {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cmp {
    #[must_use]
    pub const fn as_sql(self) -> &'static str {
        match self {
            Cmp::Eq => "=",
            Cmp::Lt => "<",
            Cmp::Le => "<=",
            Cmp::Gt => ">",
            Cmp::Ge => ">=",
        }
    }

    /// Whether `a <self> b`. False when the two cannot be ordered.
    pub(super) fn holds<T: PartialOrd>(self, a: &T, b: &T) -> bool {
        match self {
            Cmp::Eq => a == b,
            Cmp::Lt => a < b,
            Cmp::Le => a <= b,
            Cmp::Gt => a > b,
            Cmp::Ge => a >= b,
        }
    }
}

/// A test on a value's text: a string as it is, any other JSON value as its
/// JSON text. A missing or `null` value fails every test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Exists,
    /// Exactly this text, case included.
    Equals(String),
    /// Contains this lowercase text, in any case.
    Contains(String),
    /// Matches this lowercase `LIKE` pattern in any case: `%` is any text,
    /// `_` one character, `\` makes the next one literal.
    Like(String),
    /// Text order by code point.
    Order(Cmp, String),
    /// The value reads as a decimal number that compares so.
    Number(Cmp, f64),
    /// The value reads as an ISO 8601 date or time that compares so, epoch ms.
    Time(Cmp, i64),
}

impl LogExpr {
    /// Always false.
    #[must_use]
    pub const fn never() -> Self {
        LogExpr::Any(Vec::new())
    }

    /// Replaces every test on a control-plane name with what `resolve` returns.
    #[must_use]
    pub fn resolve_places(self, resolve: &impl Fn(PlaceKind, &Test) -> LogExpr) -> Self {
        let each = |v: Vec<LogExpr>| v.into_iter().map(|e| e.resolve_places(resolve)).collect();

        match self {
            LogExpr::All(v) => LogExpr::All(each(v)),
            LogExpr::Any(v) => LogExpr::Any(each(v)),
            LogExpr::Not(e) => LogExpr::Not(Box::new(e.resolve_places(resolve))),
            LogExpr::Place(kind, test) => resolve(kind, &test),
            other => other,
        }
    }

    /// Whether the expression tests a name of `kind`.
    #[must_use]
    pub fn names(&self, kind: PlaceKind) -> bool {
        match self {
            LogExpr::All(v) | LogExpr::Any(v) => v.iter().any(|e| e.names(kind)),
            LogExpr::Not(e) => e.names(kind),
            LogExpr::Place(k, _) => *k == kind,
            _ => false,
        }
    }
}
