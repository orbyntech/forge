//! Access windows (D-335): the hours in which an assignment grants anything.
//! Types only; `forge-authz` reads the calendar.

use serde::{Deserialize, Serialize};

use crate::{ProfileAssignmentId, Timestamp};

/// The longest a command may go on after its window closed, in minutes.
pub const MOST_FINISH_MINUTES: u32 = 240;
/// Minutes a command may go on unless the window says otherwise.
pub const FINISH_MINUTES: u32 = 15;

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Day {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Day {
    pub const ALL: [Self; 7] = [Self::Mon, Self::Tue, Self::Wed, Self::Thu, Self::Fri, Self::Sat, Self::Sun];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mon => "mon",
            Self::Tue => "tue",
            Self::Wed => "wed",
            Self::Thu => "thu",
            Self::Fri => "fri",
            Self::Sat => "sat",
            Self::Sun => "sun",
        }
    }
}

/// A time of day, `HH:MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct TimeOfDay {
    hour: u8,
    minute: u8,
}

impl TimeOfDay {
    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }
}

impl std::fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl From<TimeOfDay> for String {
    fn from(t: TimeOfDay) -> Self {
        t.to_string()
    }
}

impl std::str::FromStr for TimeOfDay {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let number = |part: &str, below: u8| {
            let ok = part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());

            ok.then(|| part.parse::<u8>().ok()).flatten().filter(|n| *n < below)
        };
        let read = s.split_once(':').and_then(|(h, m)| Some((number(h, 24)?, number(m, 60)?)));

        read.map(|(hour, minute)| Self { hour, minute })
            .ok_or_else(|| "a time is written HH:MM, from 00:00 to 23:59".to_owned())
    }
}

impl TryFrom<String> for TimeOfDay {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

/// When an assignment grants what its profile says. Outside of it the
/// assignment grants nothing, at any enforcement point.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessWindow {
    /// What it is for, such as `Night maintenance`.
    pub name: String,
    /// The days on which it opens.
    pub days: Vec<Day>,
    pub start: TimeOfDay,
    /// At or before `start`: on the next day.
    pub end: TimeOfDay,
    /// An IANA time zone, such as `Europe/Amsterdam`.
    pub zone: String,
    /// The first and the last day on which it opens (`YYYY-MM-DD`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_day: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_day: Option<String>,
    /// Minutes a command that is running when it closes may go on. A shell
    /// is closed at once.
    pub finish_minutes: u32,
    /// A shell or command in it needs a reason.
    pub reason_required: bool,
    /// Rules that ask for an approval do not hold in it.
    pub skip_approval: bool,
}

/// One time a window is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub from: Timestamp,
    pub until: Timestamp,
}

/// Access that ends at a known time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenAccess {
    pub assignment: ProfileAssignmentId,
    pub ends_at: Timestamp,
    /// `None`: the assignment itself expires then.
    pub window: Option<AccessWindow>,
}

/// Access a closed window would give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedAccess {
    pub assignment: ProfileAssignmentId,
    pub window: AccessWindow,
    /// When it last closed, if that was in the past week.
    pub closed_at: Option<Timestamp>,
    /// `None`: it does not open again.
    pub next: Option<Opening>,
    /// The window and its next opening in words.
    pub text: String,
}

/// When somebody's access to something begins and ends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccessTimes {
    /// Access that does not end by itself.
    pub standing: bool,
    pub open: Vec<OpenAccess>,
    pub closed: Vec<ClosedAccess>,
}

impl AccessTimes {
    /// When the access ends; `None` when it does not, or there is none.
    #[must_use]
    pub fn ends(&self) -> Option<&OpenAccess> {
        if self.standing { None } else { self.open.iter().max_by_key(|o| o.ends_at) }
    }

    /// Whether every assignment that gives the access asks for a reason.
    #[must_use]
    pub fn reason_required(&self) -> bool {
        !self.standing
            && !self.open.is_empty()
            && self.open.iter().all(|o| o.window.as_ref().is_some_and(|w| w.reason_required))
    }

    /// The open window in which approvals are not asked for.
    #[must_use]
    pub fn skips_approval(&self) -> Option<&AccessWindow> {
        self.open.iter().filter_map(|o| o.window.as_ref()).find(|w| w.skip_approval)
    }

    /// Until when a command may finish, when its access ended only because a
    /// window closed. `None`: it ended for another reason, or long ago.
    #[must_use]
    pub fn finish_by(&self) -> Option<Timestamp> {
        if self.standing || !self.open.is_empty() {
            return None;
        }

        self.closed
            .iter()
            .filter_map(|c| c.closed_at.map(|at| Timestamp(at.0 + i64::from(c.window.finish_minutes) * 60_000)))
            .max_by_key(|t| t.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_strictly() {
        assert_eq!("03:05".parse::<TimeOfDay>().unwrap().to_string(), "03:05");

        for bad in ["24:00", "3:00", "03:60", "0300", "+3:00", "03:0a", ""] {
            assert!(bad.parse::<TimeOfDay>().is_err(), "{bad}");
        }
    }
}
