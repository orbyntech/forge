//! Duration and time flags.

use crate::commands::tunnel::parse_lifetime;
use crate::error::{CliError, Result};

/// A duration flag (`30m`, `2h`, `1d`, `1h30m`) in seconds.
pub fn parse_duration(flag: &str, s: &str) -> Result<u64> {
    let bad = || CliError::usage(format!("--{flag} {s}: use a duration like 30m, 2h, 1d or 1h30m"));
    match parse_lifetime(s).map_err(|_| bad())? {
        Some(minutes) => minutes.checked_mul(60).ok_or_else(bad),
        None => Err(bad()),
    }
}

/// Two ASCII digits or more as a number.
fn num(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

/// RFC 3339 (`2026-11-20T02:00:00Z`, `2026-11-20T04:00+02:00`, seconds and
/// fractions optional) as epoch milliseconds.
fn rfc3339(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, rest) = s.split_at_checked(10)?;
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    let mut d = date.split('-');
    let (y, mo, da) = (num(d.next()?)?, num(d.next()?)?, num(d.next()?)?);

    // The offset: `Z`, or `+HH:MM` / `-HH:MM` at the end.
    let (clock, offset_secs) = if let Some(c) = rest.strip_suffix(['Z', 'z']) {
        (c, 0)
    } else {
        let at = rest.rfind(['+', '-'])?;
        let (c, off) = rest.split_at(at);
        let sign = if off.starts_with('-') { -1 } else { 1 };
        let (h, m) = off.get(1..)?.split_once(':')?;
        (c, sign * (num(h)? * 3600 + num(m)? * 60))
    };

    let (hms, frac) = clock.split_once('.').unwrap_or((clock, ""));
    let mut t = hms.split(':');
    let (h, mi) = (num(t.next()?)?, num(t.next()?)?);
    let sec = t.next().map_or(Some(0), num)?;

    if t.next().is_some() || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    let ms_part: i64 = format!("{frac:0<3}").get(..3).and_then(num).unwrap_or(0);
    let month = time::Month::try_from(u8::try_from(mo).ok()?).ok()?;
    let date = time::Date::from_calendar_date(i32::try_from(y).ok()?, month, u8::try_from(da).ok()?).ok()?;
    let clock = time::Time::from_hms(u8::try_from(h).ok()?, u8::try_from(mi).ok()?, u8::try_from(sec).ok()?).ok()?;
    let offset = time::UtcOffset::from_whole_seconds(i32::try_from(offset_secs).ok()?).ok()?;
    let at = time::PrimitiveDateTime::new(date, clock).assume_offset(offset);

    at.unix_timestamp().checked_mul(1000)?.checked_add(ms_part)
}

/// A time flag: RFC 3339 or epoch milliseconds.
pub fn parse_time(flag: &str, s: &str) -> Result<i64> {
    num(s.trim()).or_else(|| rfc3339(s)).ok_or_else(|| {
        CliError::usage(format!("--{flag} {s}: use RFC 3339 (such as 2026-11-20T02:00:00Z) or epoch milliseconds"))
    })
}
