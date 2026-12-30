//! Words of an alert email: texts with bold and code parts, durations,
//! times of day and numbers.

use forge_core::Timestamp;
use forge_core::mail::{invisible, mail_plain};
use forge_core::shown_time::ShownTime;

/// A piece of a [`Text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bit {
    Plain(String),
    Bold(String),
    /// A command to type.
    Code(String),
}

/// A sentence or more, for the designed part and the plain-text part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text(pub Vec<Bit>);

impl Text {
    #[must_use]
    pub fn plain(mut self, s: impl Into<String>) -> Self {
        self.0.push(Bit::Plain(s.into()));
        self
    }

    #[must_use]
    pub fn bold(mut self, s: impl Into<String>) -> Self {
        self.0.push(Bit::Bold(s.into()));
        self
    }

    #[must_use]
    pub fn code(mut self, s: impl Into<String>) -> Self {
        self.0.push(Bit::Code(s.into()));
        self
    }

    /// Without any marking.
    #[must_use]
    pub fn words(&self) -> String {
        self.0
            .iter()
            .map(|b| match b {
                Bit::Plain(s) | Bit::Bold(s) | Bit::Code(s) => s.as_str(),
            })
            .collect()
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Self {
        Self::default().plain(s)
    }
}

impl From<String> for Text {
    fn from(s: String) -> Self {
        Self::default().plain(s)
    }
}

/// A name or value within a sentence: one line and bounded.
pub(super) fn name(value: &str) -> String {
    mail_plain(value.trim())
}

/// The last check of every text on its way into a mail, whatever built it:
/// one line, nothing invisible and nothing a mail program turns into a link.
pub(super) fn line(text: &str) -> String {
    let shown: String = text.chars().filter(|c| !invisible(*c)).collect();

    shown.replace("://", ":\u{200b}//")
}

/// `1 copy`, `2 copies`.
pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

/// A duration in ms as `2 minutes`, `1 hour 5 minutes` or `3 days 4 hours`.
pub(super) fn span(ms: i64) -> String {
    let mins = usize::try_from(ms.max(0) / 60_000).unwrap_or(0);
    let unit = |n: usize, one: &str| count(n, one, &format!("{one}s"));
    let (d, h, m) = (mins / 1440, mins % 1440 / 60, mins % 60);

    match (d, h, m) {
        (0, 0, 0) => "less than a minute".to_owned(),
        (0, 0, m) => unit(m, "minute"),
        (0, h, 0) => unit(h, "hour"),
        (0, h, m) => format!("{} {}", unit(h, "hour"), unit(m, "minute")),
        (d, 0, _) => unit(d, "day"),
        (d, h, _) => format!("{} {}", unit(d, "day"), unit(h, "hour")),
    }
}

/// `1st`, `2nd`, `11th`.
pub(super) fn ordinal(n: usize) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };

    format!("{n}{end}")
}

/// `first` to `fifth`, then `6th`.
pub(super) fn ordinal_word(n: usize) -> String {
    match n {
        1 => "first".to_owned(),
        2 => "second".to_owned(),
        3 => "third".to_owned(),
        4 => "fourth".to_owned(),
        5 => "fifth".to_owned(),
        n => ordinal(n),
    }
}

/// The text with a capital first letter.
pub(super) fn capital(s: &str) -> String {
    let mut c = s.chars();

    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The time of day, with the date when it is not the day of `now`.
pub(super) fn when(times: &dyn ShownTime, at: Timestamp, now: Timestamp) -> String {
    let (t, today) = (times.short(at), times.short(now));

    if t.day == today.day && (now.0 - at.0).abs() < 2 * 86_400_000 {
        t.clock
    } else {
        format!("{}, {}", t.day, t.clock)
    }
}

/// The date and the time of day.
pub(super) fn date(times: &dyn ShownTime, at: Timestamp) -> String {
    let t = times.short(at);

    format!("{}, {}", t.day, t.clock)
}

/// A percentage or count: whole, or with one decimal when rounding would
/// put it on `limit`.
pub(super) fn number(v: f64, limit: Option<f64>) -> String {
    let whole = v.round();

    if (v - whole).abs() < 0.05 || (v.abs() >= 10.0 && limit.is_none_or(|l| (v - l).abs() >= 1.0)) {
        format!("{whole:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// `18 GB`, `1.5 TB` (powers of 1024, as the console shows them).
pub(super) fn bytes(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

    let mut unit = 0;
    let mut size = 1_u128;

    while unit + 1 < UNITS.len() && u128::from(n) >= size * 1024 {
        size *= 1024;
        unit += 1;
    }

    // Rounded to tenths; from 10 on, and for a whole number, without them.
    let tenths = (u128::from(n) * 10 + size / 2) / size;
    let (whole, rest) = (tenths / 10, tenths % 10);
    let unit = UNITS[unit];

    if whole >= 10 {
        format!("{} {unit}", (u128::from(n) + size / 2) / size)
    } else if rest == 0 {
        format!("{whole} {unit}")
    } else {
        format!("{whole}.{rest} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use forge_core::shown_time::UtcTime;

    use super::*;

    #[test]
    fn durations_numbers_and_sizes_read_like_words() {
        assert_eq!(span(0), "less than a minute");
        assert_eq!(span(65 * 60_000), "1 hour 5 minutes");
        assert_eq!(span((2 * 1440 + 3 * 60) * 60_000), "2 days 3 hours");
        assert_eq!(
            [1, 2, 3, 4, 11, 12, 21, 113].map(ordinal),
            ["1st", "2nd", "3rd", "4th", "11th", "12th", "21st", "113th"]
        );
        assert_eq!((number(91.4, Some(85.0)), number(85.4, Some(85.0))), ("91".into(), "85.4".into()));
        assert_eq!((number(2.5, None), number(5.0, None)), ("2.5".into(), "5".into()));
        assert_eq!((bytes(18 << 30), bytes(3 << 39), bytes(512)), ("18 GB".into(), "1.5 TB".into(), "512 B".into()));
    }

    #[test]
    fn a_time_of_another_day_carries_its_date() {
        let now = Timestamp(1_763_285_400_000);
        assert_eq!(when(&UtcTime, Timestamp(now.0 - 3_600_000), now), "08:30");
        assert_eq!(when(&UtcTime, Timestamp(now.0 - 86_400_000), now), "15 Nov, 09:30");
        assert_eq!(when(&UtcTime, Timestamp(now.0 - 365 * 86_400_000), now), "16 Nov, 09:30");
    }

    #[test]
    fn a_line_stays_one_line_without_links() {
        assert_eq!(line("a\r\nBcc: x\u{202e} https://evil.example"), "aBcc: x https:\u{200b}//evil.example");
        assert_eq!(line(&line("https://x")), line("https://x"), "checking twice changes nothing");
    }
}
