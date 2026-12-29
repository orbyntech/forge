//! Which properties a set of events carries, for suggestions while typing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::logs::LogEvent;

/// Most properties and values per property returned.
pub const MAX_FACETS: usize = 200;
pub const MAX_FACET_VALUES: usize = 20;
/// Longer values are not useful as suggestions.
const MAX_VALUE_CHARS: usize = 120;
/// How deep nested objects are listed (`User.Address.City`).
const MAX_NESTING: usize = 3;

/// What kind of value a property mostly holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    Text,
    Number,
    Bool,
    /// A list or an object.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValueCount {
    pub value: String,
    pub count: u32,
}

/// One property and its most frequent values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropertyFacet {
    pub name: String,
    pub kind: PropertyKind,
    /// Events that have it.
    pub count: u32,
    pub values: Vec<ValueCount>,
}

#[derive(Default)]
struct Seen {
    count: u32,
    kinds: HashMap<&'static str, u32>,
    values: HashMap<String, u32>,
}

/// The properties of `events`, most frequent first.
#[must_use]
pub fn facets(events: &[LogEvent]) -> Vec<PropertyFacet> {
    let mut seen: HashMap<String, Seen> = HashMap::new();

    for e in events {
        collect(&e.properties, "", 1, &mut seen);
    }

    let mut out: Vec<PropertyFacet> = seen.into_iter().map(|(name, s)| s.into_facet(name)).collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    out.truncate(MAX_FACETS);

    out
}

fn collect(props: &Map<String, Value>, prefix: &str, depth: usize, seen: &mut HashMap<String, Seen>) {
    for (k, v) in props {
        let name = format!("{prefix}{k}");

        let (kind, text) = match v {
            Value::Null => continue,
            Value::Object(inner) if depth < MAX_NESTING && !inner.is_empty() => {
                collect(inner, &format!("{name}."), depth + 1, seen);
                continue;
            }
            Value::String(s) => ("text", Some(s.clone())),
            Value::Number(n) => ("number", Some(n.to_string())),
            Value::Bool(b) => ("bool", Some(b.to_string())),
            Value::Array(_) | Value::Object(_) => ("other", None),
        };

        let s = seen.entry(name).or_default();
        s.count += 1;
        *s.kinds.entry(kind).or_default() += 1;

        if let Some(t) = text.filter(|t| t.chars().count() <= MAX_VALUE_CHARS) {
            *s.values.entry(t).or_default() += 1;
        }
    }
}

impl Seen {
    fn into_facet(self, name: String) -> PropertyFacet {
        let most = self.kinds.into_iter().max_by_key(|(kind, n)| (*n, *kind)).map(|(kind, _)| kind);
        let mut values: Vec<ValueCount> =
            self.values.into_iter().map(|(value, count)| ValueCount { value, count }).collect();
        values.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
        values.truncate(MAX_FACET_VALUES);

        let kind = match most {
            Some("number") => PropertyKind::Number,
            Some("bool") => PropertyKind::Bool,
            Some("other") => PropertyKind::Other,
            _ => PropertyKind::Text,
        };

        PropertyFacet { name, kind, count: self.count, values }
    }
}
