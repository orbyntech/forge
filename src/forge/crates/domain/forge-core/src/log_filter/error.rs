//! Why a search could not be read.

use std::fmt;

/// A search that looks like an expression but cannot be read as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterError {
    pub message: String,
    /// The 1-based character the problem starts at.
    pub position: usize,
}

impl FilterError {
    /// A problem at the 0-based character `at`.
    pub(super) fn new(at: usize, message: impl Into<String>) -> Self {
        Self { message: message.into(), position: at + 1 }
    }
}

/// The console reads the position from this text, so its form stays.
impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (character {})", self.message, self.position)
    }
}

impl std::error::Error for FilterError {}
