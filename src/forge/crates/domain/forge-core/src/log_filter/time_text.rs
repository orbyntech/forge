//! Dates and times as people and services write them.

use crate::logs::parse_rfc3339_ms;

const MINUTE_MS: i64 = 60_000;

/// Epoch ms of `2026-10-16`, `2026-10-16 08:30`, `2026-10-16T08:30:05.250Z`
/// or the same with an offset. A time without one is `utc_offset_min`
/// minutes ahead of UTC.
pub(super) fn parse(s: &str, utc_offset_min: i32) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = (s.get(..10)?, s.get(10..)?);

    if rest.is_empty() {
        let ms = parse_rfc3339_ms(&format!("{date}T00:00:00"))?;
        return Some(ms - i64::from(utc_offset_min) * MINUTE_MS);
    }

    // Seconds are optional.
    let (clock, tail) = (rest.get(..6)?, rest.get(6..)?);
    let seconds = if tail.starts_with(':') { "" } else { ":00" };
    let ms = parse_rfc3339_ms(&format!("{date}{clock}{seconds}{tail}"))?;
    let zoned = tail.contains(['Z', 'z', '+', '-']);

    Some(if zoned { ms } else { ms - i64::from(utc_offset_min) * MINUTE_MS })
}

/// A decimal number: digits, an optional sign, fraction and exponent. Not
/// `inf`, `nan` or `0x10`, which engines read in different ways.
pub(super) fn number(s: &str) -> Option<f64> {
    let plain = |c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E');
    let first = s.strip_prefix('-').unwrap_or(s).chars().next()?;

    if !first.is_ascii_digit() || s.ends_with('.') || s.contains(".e") || s.contains(".E") || !s.chars().all(plain) {
        return None;
    }

    s.parse::<f64>().ok().filter(|n| n.is_finite())
}
