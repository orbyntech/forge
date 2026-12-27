//! Alert rules about terminals (D-325): somebody opens one, or runs a
//! command that matches.
//!
//! These rules watch events, not a state that is measured, so they do not
//! go through the evaluator. A match opens an alarm for that rule and
//! terminal; further matches in the same terminal are added to its
//! timeline instead of sending a message each. The alarm resolves by
//! itself: when the terminal ends (`terminal.open`), or when nothing
//! matched for a while (`terminal.command`).

mod rule;
mod templates;
mod watch;

pub use rule::{Field, Op, TerminalCondition, TerminalRule, matching};
pub(crate) use templates::templates;
pub use watch::TerminalRules;
pub(crate) use watch::owns;

/// Somebody opened a terminal.
pub const TERMINAL_OPEN: &str = "terminal.open";
/// Somebody ran a command in a terminal.
pub const TERMINAL_COMMAND: &str = "terminal.command";

/// Whether a rule with this subject is about terminals.
#[must_use]
pub fn is_terminal(subject: &str) -> bool {
    matches!(subject, TERMINAL_OPEN | TERMINAL_COMMAND)
}

#[cfg(test)]
mod tests;
