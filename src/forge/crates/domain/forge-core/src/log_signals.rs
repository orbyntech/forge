//! Log signals: named, saved filters of the log search ("signals" in Seq).
//!
//! A signal stores what the Logs page filters on: services, nodes, levels,
//! source, container, stack and the search text, which can hold property
//! filters such as `Worker="pm-rotation"`. Signals are personal: a user only
//! reads and writes their own. Applying one runs an ordinary log search, so
//! it never shows more than the user may read.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::logs::{LogLevel, LogSource};
use crate::{DomainError, DomainResult, LogSignalId, Timestamp, UserId};

/// Most signals one user can hold.
pub const MAX_SIGNALS: usize = 50;
/// Longest signal name, in characters.
pub const MAX_NAME_CHARS: usize = 60;
/// Longest search text a signal keeps, in characters.
pub const MAX_QUERY_CHARS: usize = 500;
/// Most entries in each id list of a filter.
pub const MAX_LIST: usize = 100;

/// What a signal filters on; every field is optional and they combine with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogSignalFilter {
    /// Whole services (every node), by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    /// Single nodes of services, as `serviceId:serverId`; OR'ed with `services`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<String>,
    /// Only events from these nodes, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Only these levels; empty means every level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<LogLevel>,
    /// Only events from this source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<LogSource>,
    /// Only lines of this container (by name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    /// Only lines of this compose stack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// Search text: free words and `Property="value"` filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
}

impl LogSignalFilter {
    /// Whether the filter matches every event, so saving it would be pointless.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &Self::default() || self.normalized() == Self::default()
    }

    /// Trims text, drops empty strings and repeats, and sorts lists, so equal
    /// filters compare equal.
    #[must_use]
    pub fn normalized(&self) -> Self {
        let list = |v: &[String]| {
            let mut out: Vec<String> = v.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
            out.sort();
            out.dedup();
            out
        };
        let text = |v: &Option<String>| v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let mut levels = self.levels.clone();
        levels.sort_by_key(|l| l.as_str());
        levels.dedup();

        Self {
            services: list(&self.services),
            instances: list(&self.instances),
            nodes: list(&self.nodes),
            levels,
            source: self.source,
            container: text(&self.container),
            stack: text(&self.stack),
            q: text(&self.q),
        }
    }

    /// Checks the sizes; the ids themselves are checked by the search that
    /// uses them, like the same values in the Logs page URL.
    pub fn validate(&self) -> DomainResult<()> {
        let lists = [("services", &self.services), ("instances", &self.instances), ("nodes", &self.nodes)];

        for (name, v) in lists {
            if v.len() > MAX_LIST {
                return Err(DomainError::Invalid(format!("at most {MAX_LIST} {name} in a signal")));
            }

            if v.iter().any(|s| s.len() > 200) {
                return Err(DomainError::Invalid(format!("an entry of {name} is too long")));
            }
        }

        if self.q.as_deref().is_some_and(|q| q.chars().count() > MAX_QUERY_CHARS) {
            return Err(DomainError::Invalid(format!("the search text is at most {MAX_QUERY_CHARS} characters")));
        }

        for (name, v) in [("container", &self.container), ("stack", &self.stack)] {
            if v.as_deref().is_some_and(|s| s.len() > 200) {
                return Err(DomainError::Invalid(format!("{name} is too long")));
            }
        }

        if self.is_empty() {
            return Err(DomainError::Invalid("a signal needs at least one filter".into()));
        }

        Ok(())
    }
}

/// Checks a signal name: 1 to [`MAX_NAME_CHARS`] characters, no line breaks.
pub fn validate_name(name: &str) -> DomainResult<String> {
    let n = name.trim();

    if n.is_empty() || n.chars().count() > MAX_NAME_CHARS || n.chars().any(char::is_control) {
        return Err(DomainError::Invalid(format!("a signal name is 1 to {MAX_NAME_CHARS} characters on one line")));
    }

    Ok(n.to_owned())
}

/// One stored signal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogSignal {
    pub id: LogSignalId,
    pub user_id: UserId,
    pub name: String,
    pub filter: LogSignalFilter,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What [`LogSignalRepository::create_signal`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalCreated {
    /// Stored.
    Created,
    /// The user has a signal with that name already.
    NameTaken,
    /// The user holds `max` signals already.
    Full,
}

#[async_trait]
pub trait LogSignalRepository: Send + Sync + std::fmt::Debug {
    /// The user's signals by name (at most [`MAX_SIGNALS`]).
    async fn list_signals(&self, user: UserId) -> DomainResult<Vec<LogSignal>>;
    /// Stores a signal unless the name is taken or the user holds `max`
    /// already. One statement, so two concurrent creates can't pass the cap.
    async fn create_signal(&self, signal: &LogSignal, max: usize) -> DomainResult<SignalCreated>;
    /// Replaces the name and filter of the user's signal; `Ok(false)` if the
    /// user has no such signal, `Err(Conflict)` if the new name is taken.
    async fn update_signal(&self, signal: &LogSignal) -> DomainResult<bool>;
    /// Deletes the user's signal; `false` if there was none.
    async fn delete_signal(&self, user: UserId, id: LogSignalId) -> DomainResult<bool>;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // reason: tests
mod tests {
    use super::*;

    #[test]
    fn empty_filters_are_refused() {
        let f = LogSignalFilter { q: Some("   ".into()), services: vec![String::new()], ..Default::default() };
        assert!(f.is_empty());
        assert!(f.validate().is_err());
    }

    #[test]
    fn a_property_search_is_a_filter() {
        let f = LogSignalFilter { q: Some(r#"Worker="pm-rotation""#.into()), ..Default::default() };
        assert!(f.validate().is_ok());
    }

    #[test]
    fn normalized_sorts_and_trims() {
        let f = LogSignalFilter {
            services: vec!["b".into(), " a ".into(), "b".into()],
            levels: vec![LogLevel::Warning, LogLevel::Error, LogLevel::Warning],
            q: Some("  x ".into()),
            ..Default::default()
        };
        let n = f.normalized();
        assert_eq!(n.services, ["a", "b"]);
        assert_eq!(n.levels.len(), 2);
        assert_eq!(n.q.as_deref(), Some("x"));
    }

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(validate_name("  Workers  ").unwrap(), "Workers");
        assert!(validate_name("").is_err());
        assert!(validate_name("a\nb").is_err());
        assert!(validate_name(&"x".repeat(61)).is_err());
    }

    #[test]
    fn unknown_fields_are_refused() {
        assert!(serde_json::from_str::<LogSignalFilter>(r#"{"q":"x","oops":1}"#).is_err());
    }
}
