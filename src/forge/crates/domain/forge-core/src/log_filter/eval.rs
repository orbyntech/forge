//! Evaluates an expression on one event. This defines the language; the SQL
//! of the analytics engines must agree with it (the worker's conformance
//! tests compare them).

use std::borrow::Cow;

use serde_json::Value;

use super::expr::{LogExpr, Operand, PropertyName, Test, TextColumn, TimeColumn};
use super::time_text;
use crate::logs::LogEvent;

impl LogExpr {
    /// Whether `e` satisfies the expression.
    #[must_use]
    pub fn matches(&self, e: &LogEvent) -> bool {
        match self {
            LogExpr::All(v) => v.iter().all(|x| x.matches(e)),
            LogExpr::Any(v) => v.iter().any(|x| x.matches(e)),
            LogExpr::Not(x) => !x.matches(e),
            LogExpr::Text(t) => {
                contains(&e.message, t) || e.exception.as_deref().is_some_and(|exception| contains(exception, t))
            }
            LogExpr::Value(operand, test) => test.matches(read(e, operand).as_deref()),
            LogExpr::Time(TimeColumn::Event, cmp, at) => cmp.holds(&e.ts.0, at),
            LogExpr::Time(TimeColumn::Ingested, cmp, at) => cmp.holds(&e.ingest_ts.0, at),
            LogExpr::Levels(levels) => levels.contains(&e.level),
            LogExpr::EventType(t) => e.event_type == *t,
            LogExpr::Services(ids) => e.service_id.is_some_and(|id| ids.contains(&id)),
            LogExpr::Nodes(ids) => e.server_id.is_some_and(|id| ids.contains(&id)),
            LogExpr::Place(..) => false,
        }
    }
}

impl Test {
    /// Whether `value` passes; a missing value never does.
    #[must_use]
    pub fn matches(&self, value: Option<&str>) -> bool {
        let Some(v) = value else { return false };

        match self {
            Test::Exists => true,
            Test::Equals(want) => v == want,
            Test::Contains(want) => contains(v, want),
            Test::Like(pattern) => like(&v.to_lowercase(), pattern),
            Test::Order(cmp, want) => cmp.holds(&v, &want.as_str()),
            Test::Number(cmp, want) => time_text::number(v).is_some_and(|n| cmp.holds(&n, want)),
            Test::Time(cmp, want) => time_text::parse(v, 0).is_some_and(|t| cmp.holds(&t, want)),
        }
    }
}

fn contains(text: &str, lowercase: &str) -> bool {
    text.to_lowercase().contains(lowercase)
}

pub(super) fn read<'e>(e: &'e LogEvent, operand: &Operand) -> Option<Cow<'e, str>> {
    let column = match operand {
        Operand::Property(p) => return property(e, p),
        Operand::Column(c) => *c,
    };

    let text = match column {
        TextColumn::Message => Some(e.message.as_str()),
        TextColumn::Template => Some(e.message_template.as_str()),
        TextColumn::Exception => e.exception.as_deref(),
        TextColumn::TraceId => e.trace_id.as_deref(),
        TextColumn::SpanId => e.span_id.as_deref(),
        TextColumn::Source => Some(e.source.as_str()),
        TextColumn::Stream => e.stream.map(|s| s.as_str()),
        TextColumn::Container => e.container_name.as_deref(),
        TextColumn::ContainerId => e.container_id.as_deref(),
        TextColumn::Stack => e.stack.as_deref(),
        TextColumn::Properties => {
            return (!e.properties.is_empty()).then(|| Cow::Owned(Value::Object(e.properties.clone()).to_string()));
        }
    };

    text.filter(|t| !t.is_empty()).map(Cow::Borrowed)
}

fn property<'e>(e: &'e LogEvent, p: &PropertyName) -> Option<Cow<'e, str>> {
    let whole = e.properties.get(&p.name).and_then(value_text);
    if whole.is_some() {
        return whole;
    }

    let (first, rest) = p.path.split_first()?;
    let value = rest.iter().try_fold(e.properties.get(first)?, |v, step| v.get(step))?;

    value_text(value)
}

fn value_text(v: &Value) -> Option<Cow<'_, str>> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(Cow::Borrowed(s)),
        other => Some(Cow::Owned(other.to_string())),
    }
}

/// `LIKE` with `\` as the escape character. Linear in the text for each `%`:
/// a failed match only goes back to the last `%`.
fn like(text: &str, pattern: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let pattern = pattern_parts(pattern);
    let (mut t, mut p) = (0, 0);
    let mut retry: Option<(usize, usize)> = None;

    while t < text.len() {
        match pattern.get(p) {
            Some(Part::Any) => {
                retry = Some((t, p + 1));
                p += 1;
            }
            Some(part) if *part == Part::One || *part == Part::Char(text[t]) => {
                t += 1;
                p += 1;
            }
            _ => {
                let Some((from, after)) = retry else { return false };
                retry = Some((from + 1, after));
                (t, p) = (from + 1, after);
            }
        }
    }

    pattern[p..].iter().all(|part| *part == Part::Any)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Any,
    One,
    Char(char),
}

fn pattern_parts(pattern: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut chars = pattern.chars();

    while let Some(c) = chars.next() {
        out.push(match c {
            '%' => Part::Any,
            '_' => Part::One,
            '\\' => Part::Char(chars.next().unwrap_or('\\')),
            c => Part::Char(c),
        });
    }

    out
}
