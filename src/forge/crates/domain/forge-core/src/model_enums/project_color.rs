//! The colour of a project in the console.

use serde::{Deserialize, Serialize};

/// A project's colour: one name of the console's fixed palette. Stored and
/// sent as its lower-case name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectColor {
    Blue,
    Teal,
    Green,
    Violet,
    Indigo,
    Orange,
    Amber,
    Red,
}

impl ProjectColor {
    /// Every palette colour, in the console's order.
    pub const ALL: [ProjectColor; 8] =
        [Self::Blue, Self::Teal, Self::Green, Self::Violet, Self::Indigo, Self::Orange, Self::Amber, Self::Red];

    /// The stored and serialised name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Teal => "teal",
            Self::Green => "green",
            Self::Violet => "violet",
            Self::Indigo => "indigo",
            Self::Orange => "orange",
            Self::Amber => "amber",
            Self::Red => "red",
        }
    }
}

impl std::str::FromStr for ProjectColor {
    type Err = crate::DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL.into_iter().find(|c| c.as_str() == s).ok_or_else(|| {
            let names: Vec<&str> = Self::ALL.iter().map(|c| c.as_str()).collect();

            crate::DomainError::Invalid(format!("unknown project colour {s:?}: use one of {}", names.join(", ")))
        })
    }
}

impl std::fmt::Display for ProjectColor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
