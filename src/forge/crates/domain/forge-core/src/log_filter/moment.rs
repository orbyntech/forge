//! `now()` and `now() - 1h`: times relative to when a search runs, so a
//! saved search keeps meaning "the last hour".

use super::FilterError;
use super::lexer::{Tok, Token};
use crate::Timestamp;

const NOW: &str = "now()";

/// The clock of whoever wrote a search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderClock {
    /// What `now()` stands for.
    pub now: Timestamp,
    /// Minutes the reader's clock is ahead of UTC, for dates written without
    /// an offset.
    pub utc_offset_min: i32,
}

impl ReaderClock {
    /// A reader in UTC.
    #[must_use]
    pub const fn utc(now: Timestamp) -> Self {
        Self { now, utc_offset_min: 0 }
    }
}

/// A relative time as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Moment {
    pub raw: String,
    /// Epoch ms.
    pub at: i64,
    /// The tokens it takes.
    pub len: usize,
}

/// The relative time `tokens` start with; `None` when they start with
/// something else. The span may touch the sign or not: `now()-1h`, `now() - 1h`.
pub(super) fn moment(tokens: &[Token], now: Timestamp) -> Option<Result<Moment, FilterError>> {
    let word = |i: usize| match tokens.get(i).map(|t| &t.tok) {
        Some(Tok::Word(w)) => Some(w.as_str()),
        _ => None,
    };

    let first = word(0)?;
    let head = first.get(..NOW.len()).filter(|h| h.eq_ignore_ascii_case(NOW))?;
    let mut span = first[head.len()..].to_owned();
    let mut len = 1;

    while let Some(w) = word(len) {
        let sign_follows = span.is_empty() && w.starts_with(['-', '+']);
        if !sign_follows && !matches!(span.as_str(), "-" | "+") {
            break;
        }

        span.push_str(w);
        len += 1;
    }

    let at = match span.as_str() {
        "" => Some(now.0),
        s => span_ms(s).and_then(|ms| now.0.checked_add(ms)),
    };

    Some(match at {
        Some(at) => Ok(Moment { raw: format!("{NOW}{span}"), at, len }),
        None => Err(FilterError::new(
            tokens.first().map_or(0, |t| t.at),
            "write a time before now as now() - 1h, with s, m, h, d or w for the unit",
        )),
    })
}

/// `-1h30m` in ms.
fn span_ms(s: &str) -> Option<i64> {
    let (sign, mut rest) = match s.split_at_checked(1)? {
        ("-", rest) => (-1, rest),
        ("+", rest) => (1, rest),
        _ => return None,
    };

    let mut total = 0i64;

    if rest.is_empty() {
        return None;
    }

    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let n: i64 = rest[..digits].parse().ok()?;

        let unit = match rest.as_bytes()[digits].to_ascii_lowercase() {
            b's' => 1_000,
            b'm' => 60_000,
            b'h' => 3_600_000,
            b'd' => 86_400_000,
            b'w' => 604_800_000,
            _ => return None,
        };

        total = total.checked_add(n.checked_mul(unit)?)?;
        rest = &rest[digits + 1..];
    }

    Some(sign * total)
}
