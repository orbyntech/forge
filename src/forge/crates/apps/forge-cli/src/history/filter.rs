//! Filters for listing history: `--since`, `--grep`, `--failed`.

use crate::error::{CliError, Result};
use crate::history::store::Entry;

/// Parses a duration such as `90s`, `30m`, `12h`, `2d` or `1w` into milliseconds.
pub fn parse_since(s: &str) -> Result<i64> {
    let s = s.trim();
    let split = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: i64 = num.parse().map_err(|_| bad_since(s))?;

    let unit_ms = match unit {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" | "" => 86_400_000,
        "w" => 7 * 86_400_000,
        _ => return Err(bad_since(s)),
    };

    n.checked_mul(unit_ms).ok_or_else(|| bad_since(s))
}

fn bad_since(s: &str) -> CliError {
    CliError::usage(format!("--since {s}: use a number and a unit, such as 30m, 12h, 2d or 1w"))
}

/// Which entries to show.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Only entries that started at or after this time (epoch ms).
    pub since_ms: Option<i64>,
    /// Case-insensitive text in the command line or the output.
    pub grep: Option<String>,
    /// Only entries with a non-zero exit code.
    pub failed: bool,
}

impl Filter {
    /// Whether `e` passes every filter.
    #[must_use]
    pub fn matches(&self, e: &Entry) -> bool {
        if self.failed && e.exit_code == 0 {
            return false;
        }

        if self.since_ms.is_some_and(|since| e.started_at < since) {
            return false;
        }

        match &self.grep {
            Some(g) => {
                let g = g.to_lowercase();

                e.command().to_lowercase().contains(&g) || e.output.to_lowercase().contains(&g)
            }
            None => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::store::tests::entry;

    #[test]
    fn since_units() {
        assert_eq!(parse_since("2d").ok(), Some(2 * 86_400_000));
        assert_eq!(parse_since("30m").ok(), Some(1_800_000));
        assert_eq!(parse_since("1w").ok(), Some(604_800_000));
        assert_eq!(parse_since("45s").ok(), Some(45_000));
        assert_eq!(parse_since("3").ok(), Some(3 * 86_400_000));

        for bad in ["", "d", "2y", "-1d", "1.5h", "99999999999999999999d"] {
            assert!(parse_since(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn filters_combine() {
        let ok = entry("a", 1_000, 0, "all good");
        let failed = entry("b", 5_000, 3, "Error: not signed in");

        let f = Filter { failed: true, ..Filter::default() };
        assert!(!f.matches(&ok) && f.matches(&failed));

        let f = Filter { since_ms: Some(2_000), ..Filter::default() };
        assert!(!f.matches(&ok) && f.matches(&failed));

        let f = Filter { grep: Some("SIGNED".into()), ..Filter::default() };
        assert!(!f.matches(&ok) && f.matches(&failed));

        let f = Filter { grep: Some("nodes list".into()), ..Filter::default() };
        assert!(f.matches(&ok), "grep searches the command line too");
    }
}
