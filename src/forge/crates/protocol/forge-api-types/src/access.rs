//! Access profiles and groups: the bodies of creating, publishing and
//! duplicating a profile and of creating a group.

use forge_core::access_windows::{AccessWindow, Day, FINISH_MINUTES, Opening};
use forge_core::{DomainError, Timestamp};
use serde::{Deserialize, Serialize};

const fn finish_minutes() -> u32 {
    FINISH_MINUTES
}

fn every_day() -> Vec<Day> {
    Day::ALL.to_vec()
}

/// The hours in which an assignment grants anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewWindow {
    /// What it is for, such as `Night maintenance`.
    pub name: String,
    /// `mon` to `sun`: the days on which it opens; default every day.
    #[serde(default = "every_day")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub days: Vec<Day>,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`; at or before `start` means on the next day.
    pub end: String,
    /// An IANA time zone, such as `Europe/Amsterdam`.
    pub zone: String,
    /// The first and the last day on which it opens (`YYYY-MM-DD`).
    #[serde(default)]
    pub first_day: Option<String>,
    #[serde(default)]
    pub last_day: Option<String>,
    /// Minutes a command that runs when it closes may go on (0 to 240,
    /// default 15). A shell is closed at once.
    #[serde(default = "finish_minutes")]
    pub finish_minutes: u32,
    /// A shell or command in it needs a reason.
    #[serde(default)]
    pub reason_required: bool,
    /// Command rules that ask for an approval do not hold in it. Needs
    /// `remote.rules` on the scope.
    #[serde(default)]
    pub skip_approval: bool,
}

impl TryFrom<NewWindow> for AccessWindow {
    type Error = DomainError;

    fn try_from(w: NewWindow) -> Result<Self, DomainError> {
        let time = |t: &str| t.parse().map_err(DomainError::Invalid);

        Ok(Self {
            name: w.name,
            days: w.days,
            start: time(&w.start)?,
            end: time(&w.end)?,
            zone: w.zone,
            first_day: w.first_day,
            last_day: w.last_day,
            finish_minutes: w.finish_minutes,
            reason_required: w.reason_required,
            skip_approval: w.skip_approval,
        })
    }
}

/// Where an access window stands now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowStatus {
    pub open: bool,
    /// When that changes; absent when it does not open again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes_at: Option<Timestamp>,
    /// The openings of the next seven days, the present one included.
    pub openings: Vec<Opening>,
}

/// `POST /access/profiles`: a new profile from a list of actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewProfile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Action names from `GET /access/catalog`.
    pub actions: Vec<String>,
}

/// `POST /access/profiles/{id}/duplicate`: the name of the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Duplicate {
    pub name: String,
}

/// `PUT /access/profiles/{id}`: the full action list of the new revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Publish {
    pub actions: Vec<String>,
    /// The revision the change is based on; another publish meanwhile gives
    /// `409`.
    pub expected_revision: u32,
}

/// `POST /access/groups`: a new, empty group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewGroup {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[cfg(test)]
mod tests;
