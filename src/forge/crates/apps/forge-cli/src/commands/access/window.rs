//! The `--window…` flags of `forge access assignments add` (D-335).

use clap::Args;
use forge_api_types::access::NewWindow;
use forge_core::access_windows::{Day, FINISH_MINUTES};

use crate::error::{CliError, Result};

/// The hours in which an assignment grants anything.
#[derive(Args, Debug, Default)]
pub struct WindowArgs {
    /// Grant only in these hours: `HH:MM-HH:MM`. An end at or before the
    /// start is on the next day.
    #[arg(long, value_name = "HH:MM-HH:MM", requires = "zone", requires = "window_name")]
    window: Option<String>,
    /// What the window is for, such as `Night maintenance`.
    #[arg(long, requires = "window")]
    window_name: Option<String>,
    /// The window's time zone, an IANA name such as `Europe/Amsterdam`.
    #[arg(long, requires = "window")]
    zone: Option<String>,
    /// Days on which the window opens, such as `mon,tue` or `mon-fri`;
    /// default every day.
    #[arg(long, requires = "window")]
    days: Option<String>,
    /// First day on which it opens (`YYYY-MM-DD`).
    #[arg(long, requires = "window")]
    first_day: Option<String>,
    /// Last day on which it opens (`YYYY-MM-DD`).
    #[arg(long, requires = "window")]
    last_day: Option<String>,
    /// Minutes a command that runs when the window closes may go on (0 to
    /// 240, default 15). A shell is closed at once.
    #[arg(long, requires = "window")]
    finish_minutes: Option<u32>,
    /// Ask for a reason for every shell and command in the window.
    #[arg(long, requires = "window")]
    reason_required: bool,
    /// Command rules that ask for an approval do not hold in the window.
    #[arg(long, requires = "window")]
    skip_approval: bool,
}

fn day(s: &str) -> Result<usize> {
    let name = s.trim().to_lowercase();

    Day::ALL
        .iter()
        .position(|d| d.as_str() == name)
        .ok_or_else(|| CliError::usage(format!("--days: `{s}` is not one of mon, tue, wed, thu, fri, sat, sun")))
}

/// `mon,wed` or `fri-mon`.
pub(crate) fn days(s: &str) -> Result<Vec<Day>> {
    let mut out = Vec::new();

    for part in s.split(',') {
        let (from, to) = match part.split_once('-') {
            Some((from, to)) => (day(from)?, day(to)?),
            None => (day(part)?, day(part)?),
        };

        let count = (to + 7 - from) % 7 + 1;
        out.extend((from..from + count).map(|i| Day::ALL[i % 7]));
    }

    Ok(out)
}

impl WindowArgs {
    pub(super) fn read(self) -> Result<Option<NewWindow>> {
        let (Some(hours), Some(name), Some(zone)) = (self.window, self.window_name, self.zone) else {
            return Ok(None);
        };

        let (start, end) = hours
            .split_once('-')
            .ok_or_else(|| CliError::usage("--window is written HH:MM-HH:MM, such as 00:00-03:00"))?;

        Ok(Some(NewWindow {
            name,
            days: self.days.as_deref().map(days).transpose()?.unwrap_or_else(|| Day::ALL.to_vec()),
            start: start.trim().to_owned(),
            end: end.trim().to_owned(),
            zone,
            first_day: self.first_day,
            last_day: self.last_day,
            finish_minutes: self.finish_minutes.unwrap_or(FINISH_MINUTES),
            reason_required: self.reason_required,
            skip_approval: self.skip_approval,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_lists_and_ranges() {
        assert_eq!(days("mon,wed").unwrap(), [Day::Mon, Day::Wed]);
        assert_eq!(days("Fri-Mon").unwrap(), [Day::Fri, Day::Sat, Day::Sun, Day::Mon]);
        assert!(days("monday").is_err());
    }
}
