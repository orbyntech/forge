//! Times as an email shows them: in the server's time zone and in UTC.

use crate::Timestamp;

/// Writes a time for a person who may be anywhere. Always contains the time
/// in UTC.
pub trait ShownTime: Send + Sync + std::fmt::Debug {
    fn show(&self, at: Timestamp) -> String;

    /// The date and time of day in the zone, for places with little room
    /// (which say the zone once, [`ShownTime::zone_name`]).
    fn short(&self, at: Timestamp) -> ShortTime {
        ShortTime::utc(at)
    }

    /// The zone [`ShownTime::short`] writes in.
    fn zone_name(&self) -> String {
        "UTC".to_owned()
    }
}

/// A date and a time of day: `16 Nov` and `09:30`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortTime {
    pub day: String,
    pub clock: String,
}

impl ShortTime {
    /// In UTC.
    #[must_use]
    pub fn utc(at: Timestamp) -> Self {
        let (_, month, day) = civil(at);
        let secs = at.0.div_euclid(1000).rem_euclid(86_400);

        Self {
            day: format!("{day} {}", MONTHS[usize::try_from(month - 1).unwrap_or(0) % 12]),
            clock: format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60),
        }
    }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// UTC only: `2025-11-16 09:30:00 UTC`.
#[derive(Debug, Clone, Copy, Default)]
pub struct UtcTime;

impl ShownTime for UtcTime {
    fn show(&self, at: Timestamp) -> String {
        utc(at)
    }
}

/// The year, month (1 to 12) and day in UTC.
fn civil(at: Timestamp) -> (i64, i64, i64) {
    // From days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = at.0.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };

    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `2025-11-16 09:30:00 UTC`.
#[must_use]
pub fn utc(at: Timestamp) -> String {
    let (year, month, day) = civil(at);
    let rem = at.0.div_euclid(1000).rem_euclid(86_400);

    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_milliseconds_become_a_date() {
        assert_eq!(utc(Timestamp(0)), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(Timestamp(951_782_400_000)), "2000-02-29 00:00:00 UTC");
        assert_eq!(ShortTime::utc(Timestamp(951_782_400_000)).day, "29 Feb");
        let short = UtcTime.short(Timestamp(1_763_285_400_000));
        assert_eq!((short.day.as_str(), short.clock.as_str()), ("16 Nov", "09:30"));
        assert_eq!(UtcTime.show(Timestamp(1_763_285_400_000)), "2025-11-16 09:30:00 UTC");
    }
}
