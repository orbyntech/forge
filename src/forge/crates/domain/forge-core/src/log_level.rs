//! The level of a log event: Forge's six, and the names other loggers use.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The property that keeps a level name of the application's own, such as
/// `Audit`. Names that start with `@` are Forge's: ingest drops them from
/// what services send.
pub const SENT_LEVEL: &str = "@l";
/// Longest level name kept.
const MAX_NAME_CHARS: usize = 40;
/// Syslog's levels between Forge's six: they count as one of the six, and
/// keep their name because they say more than it does.
const FINER: [&str; 4] = ["notice", "alert", "emergency", "emerg"];

/// Severity, Serilog's names. Ordered from least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LogLevel {
    Verbose,
    Debug,
    Information,
    Warning,
    Error,
    Fatal,
}

impl LogLevel {
    pub const ALL: [LogLevel; 6] = [
        LogLevel::Verbose,
        LogLevel::Debug,
        LogLevel::Information,
        LogLevel::Warning,
        LogLevel::Error,
        LogLevel::Fatal,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            LogLevel::Verbose => "Verbose",
            LogLevel::Debug => "Debug",
            LogLevel::Information => "Information",
            LogLevel::Warning => "Warning",
            LogLevel::Error => "Error",
            LogLevel::Fatal => "Fatal",
        }
    }

    /// Accepts the names used by Serilog, NLog, MEL, log4net, Python and
    /// syslog, in any case. Unknown names are `None`.
    #[must_use]
    pub fn parse_lenient(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "verbose" | "trace" | "vrb" | "trc" => LogLevel::Verbose,
            "debug" | "dbg" => LogLevel::Debug,
            "information" | "info" | "inf" | "notice" => LogLevel::Information,
            "warning" | "warn" | "wrn" => LogLevel::Warning,
            "error" | "err" | "eror" | "fail" => LogLevel::Error,
            "fatal" | "critical" | "crit" | "ftl" | "alert" | "emergency" | "emerg" => LogLevel::Fatal,
            _ => return None,
        })
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LogLevel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_lenient(s).ok_or_else(|| format!("unknown log level `{s}`"))
    }
}

/// Whether `name` is only another spelling of one of the six levels, such as
/// `WARN`, and not a level of its own, such as `Notice` or `Audit`.
pub(crate) fn is_spelling(name: &str) -> bool {
    LogLevel::parse_lenient(name).is_some() && !FINER.iter().any(|own| name.trim().eq_ignore_ascii_case(own))
}

/// Reads the level an application sent. A name that is not a spelling of the
/// six keeps its wording in `props` ([`SENT_LEVEL`]) and counts as the
/// nearest level; `None` when nothing tells which that is.
pub(crate) fn sent(name: &str, props: &mut Map<String, Value>) -> Option<LogLevel> {
    let name = name.trim();
    keep_name(name, props);

    LogLevel::parse_lenient(name).or_else(|| nearest(name))
}

/// Keeps `name` when it is a level name of the application's own.
pub(crate) fn keep_name(name: &str, props: &mut Map<String, Value>) {
    let name = name.trim();
    let fits = !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS && !name.chars().any(char::is_control);

    if fits && !is_spelling(name) {
        props.insert(SENT_LEVEL.into(), Value::String(name.to_owned()));
    }
}

/// [`keep_name`] for the level word in the prefix of a plain line, such as
/// `2026-10-16 08:30:00 [notice]`.
pub(crate) fn keep_prefix_name(prefix: &str, props: &mut Map<String, Value>) {
    let mut words = prefix.rsplit(|c: char| !c.is_alphanumeric());

    if let Some(word) = words.find(|w| LogLevel::parse_lenient(w).is_some()) {
        keep_name(word, props);
    }
}

/// The level nearest to a name of another logger (Java, winston, loguru, Go)
/// or to a number between pino's and Python's tens. Not part of
/// [`LogLevel::parse_lenient`]: a plain line may start with one of these words.
fn nearest(name: &str) -> Option<LogLevel> {
    if let Ok(n) = name.parse::<u32>() {
        return Some(match n {
            0..20 => LogLevel::Verbose,
            20..30 => LogLevel::Debug,
            30..40 => LogLevel::Information,
            40..50 => LogLevel::Warning,
            50..60 => LogLevel::Error,
            _ => LogLevel::Fatal,
        });
    }

    Some(match name.to_ascii_lowercase().as_str() {
        "finest" | "finer" | "silly" | "all" => LogLevel::Verbose,
        "fine" | "config" | "http" => LogLevel::Debug,
        "success" | "audit" => LogLevel::Information,
        "severe" | "failure" | "failed" => LogLevel::Error,
        "panic" | "dpanic" => LogLevel::Fatal,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str) -> (Option<LogLevel>, Option<String>) {
        let mut props = Map::new();
        let level = sent(name, &mut props);

        (level, props.get(SENT_LEVEL).and_then(Value::as_str).map(str::to_owned))
    }

    #[test]
    fn a_plain_line_keeps_a_finer_level_too() {
        let read = |line: &str| {
            let (level, message, props) = crate::logs::plain_line(line);

            (level, message, props.get(SENT_LEVEL).and_then(Value::as_str).map(str::to_owned))
        };

        let nginx = read("2026/10/16 08:30:00 [notice] 1#1: start worker");
        assert_eq!(nginx, (Some(LogLevel::Information), "1#1: start worker".into(), Some("notice".into())));
        let plain = read("2026-10-16 08:30:00 WARN disk is full");
        assert_eq!(plain, (Some(LogLevel::Warning), "disk is full".into(), None));
        assert_eq!(read("notice the gap").2, None, "a sentence");
    }

    #[test]
    fn a_name_of_the_applications_own_is_kept() {
        assert_eq!(read(" WARN "), (Some(LogLevel::Warning), None), "a known name needs no copy");
        assert_eq!(read("Audit"), (Some(LogLevel::Information), Some("Audit".into())));
        assert_eq!(read("SEVERE"), (Some(LogLevel::Error), Some("SEVERE".into())));
        assert_eq!(read("Notice"), (Some(LogLevel::Information), Some("Notice".into())));
        assert_eq!(read("ALERT"), (Some(LogLevel::Fatal), Some("ALERT".into())));
        assert_eq!(read("Critical"), (Some(LogLevel::Fatal), None), "the usual word for Fatal");
        assert_eq!(read("Security"), (None, Some("Security".into())));
        assert_eq!(read("35"), (Some(LogLevel::Information), Some("35".into())));
        assert_eq!(read("  "), (None, None));
        assert_eq!(read(&"x".repeat(41)), (None, None));
        assert_eq!(read("a\nb"), (None, None));
    }
}
