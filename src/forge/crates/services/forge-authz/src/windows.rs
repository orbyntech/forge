//! Reads the calendar of an access window (D-335): when it is open, across
//! midnight and changes of the clock.

use forge_core::access_windows::{AccessWindow, Day, MOST_FINISH_MINUTES, Opening, TimeOfDay};
use forge_core::remote_rules::{Calendar, RuleHours};
use forge_core::{DomainError, DomainResult, Timestamp};
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};

/// Longest name of a window, in characters.
const MOST_NAME: usize = 80;
/// Days looked at in each direction: every window opens again within a week.
const WEEK: i64 = 8;

/// Reads the hours of rules for commands (D-336).
#[derive(Debug, Clone, Copy, Default)]
pub struct Hours;

impl Calendar for Hours {
    fn covers(&self, hours: &RuleHours, at: Timestamp) -> DomainResult<bool> {
        Ok(Schedule::new(&hours.window("hours"))?.at(at).open.is_some())
    }
}

/// A window whose zone and days were read.
#[derive(Debug, Clone)]
pub struct Schedule {
    pub(crate) window: AccessWindow,
    zone: TimeZone,
    first: Option<Date>,
    last: Option<Date>,
}

/// Where a moment lies in a window's calendar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moment {
    /// The opening it lies in. Openings that touch count as one.
    pub open: Option<Opening>,
    /// The end of the last opening, within the past week.
    pub closed_at: Option<Timestamp>,
    pub next: Option<Opening>,
}

fn weekday(d: Weekday) -> Day {
    match d {
        Weekday::Monday => Day::Mon,
        Weekday::Tuesday => Day::Tue,
        Weekday::Wednesday => Day::Wed,
        Weekday::Thursday => Day::Thu,
        Weekday::Friday => Day::Fri,
        Weekday::Saturday => Day::Sat,
        Weekday::Sunday => Day::Sun,
    }
}

fn date(text: Option<&str>, field: &str) -> DomainResult<Option<Date>> {
    // `Date` also reads longer forms, which would be shown back unchanged.
    text.map(|t| t.parse::<Date>().ok().filter(|d| d.to_string() == t))
        .map(|d| d.ok_or_else(|| DomainError::Invalid(format!("{field}: a day is written YYYY-MM-DD"))))
        .transpose()
}

impl Schedule {
    /// Reads and checks a window.
    pub fn new(window: &AccessWindow) -> DomainResult<Self> {
        let invalid = |m: &str| Err(DomainError::Invalid(m.to_owned()));
        let name = window.name.trim();

        if name.is_empty() || name.chars().count() > MOST_NAME || name.chars().any(char::is_control) {
            return invalid("window name: 1 to 80 characters, no control characters");
        }

        if window.days.is_empty() {
            return invalid("window days: name at least one day");
        }

        if window.finish_minutes > MOST_FINISH_MINUTES {
            return invalid("finish_minutes: 0 to 240");
        }

        let Ok(zone) = TimeZone::get(&window.zone) else {
            return invalid("window zone: use an IANA name such as `Europe/Amsterdam`");
        };

        let first = date(window.first_day.as_deref(), "first_day")?;
        let last = date(window.last_day.as_deref(), "last_day")?;

        if let (Some(first), Some(last)) = (first, last)
            && last < first
        {
            return invalid("the last day is before the first");
        }

        let mut window = window.clone();
        window.name = name.to_owned();
        window.days.sort_unstable();
        window.days.dedup();
        window.zone = zone.iana_name().unwrap_or(&window.zone).to_owned();

        Ok(Self { window, zone, first, last })
    }

    /// The window as checked: name trimmed, days in order.
    #[must_use]
    pub fn window(&self) -> &AccessWindow {
        &self.window
    }

    fn instant(&self, day: Date, t: TimeOfDay) -> Option<Timestamp> {
        let at = day.at(i8::try_from(t.hour()).ok()?, i8::try_from(t.minute()).ok()?, 0, 0);

        // A time that the clocks skip is taken as that much later.
        at.to_zoned(self.zone.clone()).ok().map(|z| Timestamp(z.timestamp().as_millisecond()))
    }

    /// The opening that begins on `day`.
    fn on(&self, day: Date) -> Option<Opening> {
        let covered = self.first.is_none_or(|f| day >= f) && self.last.is_none_or(|l| day <= l);

        if !covered || !self.window.days.contains(&weekday(day.weekday())) {
            return None;
        }

        let ends = if self.window.end > self.window.start { day } else { day.tomorrow().ok()? };
        let (from, until) = (self.instant(day, self.window.start)?, self.instant(ends, self.window.end)?);

        (from < until).then_some(Opening { from, until })
    }

    fn local(&self, at: Timestamp) -> Option<Zoned> {
        jiff::Timestamp::from_millisecond(at.0).ok().map(|t| t.to_zoned(self.zone.clone()))
    }

    /// The openings that begin in the week around `day`, oldest first, with
    /// those that touch joined.
    fn around(&self, day: Date) -> Vec<Opening> {
        let mut out: Vec<Opening> = Vec::new();

        for offset in -WEEK..=WEEK {
            let Some(o) = day.checked_add(offset.days()).ok().and_then(|d| self.on(d)) else { continue };

            match out.last_mut() {
                Some(before) if before.until >= o.from => before.until = before.until.max(o.until),
                _ => out.push(o),
            }
        }

        out
    }

    #[must_use]
    pub fn at(&self, now: Timestamp) -> Moment {
        let Some(today) = self.local(now).map(|z| z.date()) else { return Moment::default() };
        let near = self.around(today);
        let mut next = near.iter().find(|o| o.from > now).copied();

        // It has not begun yet, more than a week from now.
        if let (None, Some(first)) = (next, self.first)
            && first > today
        {
            next = self.around(first).first().copied();
        }

        Moment {
            open: near.iter().find(|o| o.from <= now && now < o.until).copied(),
            closed_at: near.iter().rev().find(|o| o.until <= now).map(|o| o.until),
            next,
        }
    }

    /// The openings that touch the week from `now` on, oldest first.
    #[must_use]
    pub fn week(&self, now: Timestamp) -> Vec<Opening> {
        let Some(today) = self.local(now).map(|z| z.date()) else { return Vec::new() };
        let end = Timestamp(now.0 + 7 * 86_400_000);

        self.around(today).into_iter().filter(|o| o.until > now && o.from < end).collect()
    }

    /// `every day` or `mon, tue`.
    fn days(&self) -> String {
        if self.window.days.len() == Day::ALL.len() {
            return "every day".to_owned();
        }

        self.window.days.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(", ")
    }

    /// The window and when it opens next, for somebody who came too early.
    #[must_use]
    pub fn describe(&self, moment: &Moment) -> String {
        let w = &self.window;
        let when = moment.next.and_then(|o| self.local(o.from)).map_or_else(
            || "It does not open again.".to_owned(),
            |z| format!("It opens next on {}.", z.strftime("%a %-d %b %Y at %H:%M")),
        );

        format!("the access window `{}` is open {}–{} {} ({}). {when}", w.name, w.start, w.end, self.days(), w.zone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(start: &str, end: &str, days: &[Day], zone: &str) -> AccessWindow {
        AccessWindow {
            name: "Night maintenance".into(),
            days: days.to_vec(),
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
            zone: zone.into(),
            first_day: None,
            last_day: None,
            finish_minutes: 15,
            reason_required: false,
            skip_approval: false,
        }
    }

    fn at(text: &str) -> Timestamp {
        Timestamp(text.parse::<jiff::Timestamp>().unwrap().as_millisecond())
    }

    fn open(s: &Schedule, text: &str) -> Option<Opening> {
        s.at(at(text)).open
    }

    #[test]
    fn it_opens_and_closes_in_its_own_zone() {
        let s = Schedule::new(&window("00:00", "03:00", &Day::ALL, "Asia/Karachi")).unwrap();

        // Karachi is five hours ahead of UTC.
        assert!(open(&s, "2026-12-28T18:59:59Z").is_none());
        assert_eq!(open(&s, "2026-12-28T19:00:00Z").unwrap().until, at("2026-12-28T22:00:00Z"));
        let m = s.at(at("2026-12-28T22:00:00Z"));
        assert_eq!((m.open, m.closed_at), (None, Some(at("2026-12-28T22:00:00Z"))));
        assert_eq!(m.next.unwrap().from, at("2026-12-29T19:00:00Z"));
        assert_eq!(
            s.describe(&m),
            "the access window `Night maintenance` is open 00:00–03:00 every day (Asia/Karachi). \
             It opens next on Wed 30 Dec 2026 at 00:00."
        );
    }

    #[test]
    fn past_midnight_belongs_to_the_day_it_opened() {
        let s = Schedule::new(&window("22:00", "02:00", &[Day::Fri], "UTC")).unwrap();

        // 2027-01-01 is a Friday.
        assert!(open(&s, "2027-01-01T01:00:00Z").is_none(), "Thursday's night is not included");
        assert!(open(&s, "2027-01-01T22:00:00Z").is_some());
        assert!(open(&s, "2027-01-02T01:59:59Z").is_some(), "Saturday morning is");
        assert!(open(&s, "2027-01-02T02:00:00Z").is_none());
    }

    #[test]
    fn the_clocks_change_inside_a_window() {
        let s = Schedule::new(&window("01:00", "04:00", &Day::ALL, "Europe/Amsterdam")).unwrap();
        let hours = |day: &str| open(&s, day).map(|o| (o.until.0 - o.from.0) / 3_600_000);

        assert_eq!(hours("2026-03-29T00:30:00Z"), Some(2), "one hour is skipped");
        assert_eq!(hours("2026-10-25T00:30:00Z"), Some(4), "one hour comes twice");
        assert_eq!(hours("2026-06-01T00:30:00Z"), Some(3));
    }

    #[test]
    fn days_that_touch_are_one_opening() {
        let s = Schedule::new(&window("00:00", "00:00", &Day::ALL, "UTC")).unwrap();
        let o = open(&s, "2026-12-28T23:59:00Z").unwrap();

        assert!(o.until.0 - o.from.0 > 7 * 86_400_000, "it does not end at midnight");

        let s = Schedule::new(&window("08:00", "09:00", &[Day::Mon, Day::Wed], "UTC")).unwrap();
        let week = s.week(at("2026-12-28T08:30:00Z"));
        assert_eq!(
            week.iter().map(|o| o.from).collect::<Vec<_>>(),
            [at("2026-12-28T08:00:00Z"), at("2026-12-30T08:00:00Z"), at("2027-01-04T08:00:00Z")]
        );
    }

    #[test]
    fn first_and_last_day() {
        let mut w = window("08:00", "10:00", &Day::ALL, "UTC");
        (w.first_day, w.last_day) = (Some("2027-03-01".into()), Some("2027-03-01".into()));
        let s = Schedule::new(&w).unwrap();

        assert_eq!(s.at(at("2026-12-28T09:00:00Z")).next.unwrap().from, at("2027-03-01T08:00:00Z"));
        assert!(open(&s, "2027-03-01T09:00:00Z").is_some());
        let over = s.at(at("2027-03-02T09:00:00Z"));
        assert_eq!((over.open, over.next), (None, None));
        assert!(s.describe(&over).ends_with("It does not open again."));
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        let ok = window("08:00", "10:00", &Day::ALL, "UTC");

        for bad in [
            AccessWindow { zone: "Mars/Olympus".into(), ..ok.clone() },
            AccessWindow { days: vec![], ..ok.clone() },
            AccessWindow { name: " ".into(), ..ok.clone() },
            AccessWindow { finish_minutes: 241, ..ok.clone() },
            AccessWindow { first_day: Some("1 March".into()), ..ok.clone() },
            AccessWindow { first_day: Some("2027-02-02".into()), last_day: Some("2027-02-01".into()), ..ok.clone() },
        ] {
            assert!(Schedule::new(&bad).is_err(), "{bad:?}");
        }

        let s = Schedule::new(&AccessWindow { days: vec![Day::Sun, Day::Mon, Day::Sun], ..ok }).unwrap();
        assert_eq!(s.window().days, [Day::Mon, Day::Sun]);
    }
}
